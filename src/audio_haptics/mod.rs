//! ★v24.60 音频震动模式 —— 独立可选事件源 (飞智八爪鱼 6 Pro 式音频触觉)。
//!
//! 架构 (v24.60 换代: 删除 YAMNet/MRX AI 层, 纯算法电平跟随引擎):
//!
//! ```text
//! [audio_engine 线程] 本模块
//!   WASAPI 环回 (默认输出设备或按进程环回, 事件唤醒/定时回退) → 单声道混音
//!     └─ 融合引擎 (dsp.rs): 频带电平跟随 + 噪声底自适应门槛 + 内容三分类
//!        (骨架=xbox-audio-rumble-studio, 映射=audio-to-controller-vibration)
//!   D: 原始左右 PCM → 每384帧回调 → 倍率/保护 → 统一输出仲裁
//!   A/B/C: 原有分析结果 → 倍率/保护 → 统一输出仲裁
//! [vibration_thread] 发布未混音游戏贡献；仲裁锁内合流并发送
//! AudioHapState.out_l/out_r 仅保留最新电平显示，不传输 D 窗口序列
//! ```
//!
//! 纪律 (用户验收红线):
//! - **默认关** (Config.toml audio_haptics.enabled=false) → out 恒 0 → 震动管线与
//!   旧版逐字节一致; 连发/组合键/DLL 震动零影响;
//! - 唯一出口由仲裁调用 `send_vibration`；D 强制逐块发送，其他更新去重/保活;
//! - 连发暂停不影响音频震动；保留音频专属白名单与退出归零;
//! - GPL/AGPL 组件禁用 (aubio/essentia 红线)。
//!
//! ★v24.51 修复 (实机"引擎运行中但马达无感"):
//! - 采集层按实际 `WaveFormat` 解码 (旧代码无条件把 4 字节当 f32, 非 float 设备直接全哑);
//! - 音频专属白名单: 独立列表 + 可关闭 + fail-closed + 按 PID 精确环回;
//! - 自检脉冲: 绕过 DSP 直写马达, 一击区分"音频链"与"马达链"。
//!
//! ★R2.21 修复 (反馈:"默认只能监测首位扬声器, 切到显示器自带扬声器才能读取"):
//! - 根因: `open_device_loopback()` 用 `get_default_device(Render)` 只绑系统默认输出设备,
//!   声音走到非默认设备 (音响) 时环回里没有数据 → 一直"等待声音";
//! - 修复: `AudioHapticsConfig.capture_device_id` 新增「采集输出设备」选项:
//!   空字符串 = 系统当前默认输出设备 (默认值不变, 老用户零感知);
//!   非空 = 按 endpoint id 枚举匹配指定设备, 找不到/被禁用则回退默认设备并写日志;
//! - GUI「监听方式」折叠区列出全部活跃渲染设备供用户自己选, 改完配置即重建采集;
//! - 默认模式下每 5s 比对系统默认设备 id, 跟随用户在系统里切换输出设备;
//! - 进程环回路径不改动 (本身是虚拟设备, 与输出设备无关)。

pub mod c_mode;
mod capture;
pub mod d_mode;
pub mod dsp;
pub mod mapping;
mod pcm;
pub mod resample;
mod scope;
mod separation;
pub mod smart;
pub mod xbox_original;

use pcm::{Packet, SampleKind};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::state::{
    audio_status_name, AudioHapState, AppState, AUDIO_STATUS_NO_DEVICE,
    AUDIO_STATUS_OFF, AUDIO_STATUS_RUNNING, AUDIO_STATUS_WAIT_GAME,
    AUDIO_STATUS_WAIT_SOUND,
};
use mapping::EngineParams;
use crate::vibration::output::{Contribution, DutyGuard, Epoch, scale_d_output};

/// 启动音频引擎线程 (main.rs 在 vibration::run 之后调用; 默认关时线程空转)。
/// spawn_supervised 是 FnMut (panic 后最多重启 10 次) → 每次调用 clone 一份 Arc。
pub fn spawn(state: Arc<AppState>) {
    crate::util::spawn_supervised("audio_engine", move || {
        let st = state.clone();
        engine_loop(st);
    });
}

// CoInitializeEx 也会为 S_FALSE 增加引用；只有本线程初始化成功才配对释放。
struct ComGuard(bool);
impl ComGuard {
    fn init() -> Self { Self(wasapi::initialize_mta().is_ok()) }
}
impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 { wasapi::deinitialize(); }
    }
}

/// WASAPI 环回采集会话。
/// `pid = Some` 表示按进程环回 (只读该 PID 的音频); `None` = 输出设备全量环回。
struct Loopback {
    stream: capture::Shared,
    packet: Packet,
    channels: usize,
    sample_rate: u32,
    pid: Option<u32>,
    /// ★R2.21 实际绑定的设备显示名 (仅设备环回有值, 写进启动日志便于验证)
    device_name: String,
    /// ★R2.21 true = 绑的是系统默认设备, 需定期检测用户切换输出设备
    follow_default: bool,
    /// ★R2.21 绑定时刻的系统默认设备 endpoint id (follow_default 时用于比对)
    bound_device_id: Option<String>,
    /// ★R2.21 上次检测默认设备是否变化
    last_default_check: Instant,
}

/// 在系统支持时按 PID 精确环回。wasapi 0.27 的 process loopback
/// 必须 `Direction::Capture` + `ShareMode::Shared`; 用自带 float32 格式 +
/// autoconvert 让音频引擎负责格式/采样率转换, 采集侧永远拿到 f32。
fn open_process_loopback(
    pid: u32,
) -> Result<Loopback, String> {
    let format = wasapi::WaveFormat::new(
        32,
        32,
        wasapi::SampleType::Float,
        48000,
        2,
        None,
    );
    let stream = capture::Shared::open(
        // WASAPI 的 false 是排除整个目标进程树，不是“仅主进程”。
        || wasapi::AudioClient::new_application_loopback_client(pid, true)
            .map_err(|e| format!("进程环回客户端: {e}")),
        &format, true, 200_000, // 保留 20ms 缓冲容量；不必等缓冲区满才读。
    )?;
    Ok(Loopback {
        stream,
        packet: Packet::new(SampleKind::F32, 48_000, 2),
        channels: 2,
        sample_rate: 48000,
        pid: Some(pid),
        device_name: String::new(),
        follow_default: false,
        bound_device_id: None,
        last_default_check: Instant::now(),
    })
}

/// ★R2.21 枚举全部活跃渲染端点, 返回 (endpoint id, 友好名)。
/// GUI「监听方式」折叠区用它填下拉框; 用户看到的名字与 Windows 声音设置一致。
pub fn list_render_devices() -> Vec<(String, String)> {
    let _com = ComGuard::init();
    let Ok(enumerator) = wasapi::DeviceEnumerator::new() else {
        return Vec::new();
    };
    let Ok(coll) = enumerator.get_device_collection(wasapi::Direction::Render) else {
        return Vec::new();
    };
    let Ok(n) = coll.get_nbr_devices() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for i in 0..n {
        if let Ok(dev) = coll.get_device_at_index(i) {
            if let Ok(id) = dev.get_id() {
                let name = dev.get_friendlyname().unwrap_or_else(|_| id.clone());
                out.push((id, name));
            }
        }
    }
    out
}

/// 打开指定输出设备 (或系统默认设备) 的共享模式环回采集。
/// 关键: 方向传 `Direction::Capture` 而设备来自 Render → wasapi-rs 自动加
/// AUDCLNT_STREAMFLAGS_LOOPBACK。优先事件唤醒，同源初始化失败则用轮询；
/// 旧系统上即使初始化成功也可能没有通知，因此仍需绝对节拍兜底。
/// `device_id` 为空 = 系统当前默认输出设备 (默认); 非空 = 按 endpoint id 精确匹配,
/// 匹配不到/设备被禁用则回退默认设备并写日志, 不会让采集无声卡死。
fn open_device_loopback(device_id: &str) -> Result<(Loopback, SampleKind), String> {
    let enumerator =
        wasapi::DeviceEnumerator::new().map_err(|e| format!("DeviceEnumerator: {e}"))?;
    let (device, bound_id, follow_default) = if device_id.is_empty() {
        let d = enumerator
            .get_default_device(wasapi::Direction::Render)
            .map_err(|e| format!("默认输出设备: {e}"))?;
        let id = d.get_id().unwrap_or_default();
        (d, id, true)
    } else {
        match enumerator.get_device(device_id) {
            Ok(d) => (d, device_id.to_string(), false),
            Err(e) => {
                crate::vibration::vib_log(&format!(
                    "[AUDIO] 指定输出设备 {device_id} 不可用 ({e}) → 回退系统默认设备"
                ));
                let d = enumerator
                    .get_default_device(wasapi::Direction::Render)
                    .map_err(|e| format!("默认输出设备: {e}"))?;
                let id = d.get_id().unwrap_or_default();
                (d, id, true)
            }
        }
    };
    let device_name = device.get_friendlyname().unwrap_or_else(|_| bound_id.clone());
    let format = device
        .get_device_format()
        .map_err(|e| format!("mixformat: {e}"))?;
    let channels = format.get_nchannels() as usize;
    let sample_rate = format.get_samplespersec();
    if !(1..=64).contains(&channels) || !(8_000..=384_000).contains(&sample_rate) {
        return Err(format!("不支持的设备参数: {sample_rate} Hz, {channels} 声道"));
    }
    let bits = format.get_bitspersample() as usize;
    let is_float = matches!(format.get_subformat(), Ok(wasapi::SampleType::Float));
    let bytes_per_sample = bits.div_ceil(8).max(1);
    let sample_kind = if is_float && bits == 32 {
        SampleKind::F32
    } else if !is_float && bits == 16 {
        SampleKind::I16
    } else if !is_float && bits == 24 && bytes_per_sample == 3 {
        SampleKind::I24Packed
    } else if !is_float && bits >= 24 && bytes_per_sample == 4 {
        // 24-in-32 容器: 有效位左对齐, 按 i32 / 2^31 归一即可
        SampleKind::I32
    } else {
        return Err(format!(
            "不支持的设备混音格式 (float={is_float}, {bits}bit, {bytes_per_sample}B/样本)"
        ));
    };
    let stream = capture::Shared::open(
        || device.get_iaudioclient().map_err(|e| format!("IAudioClient: {e}")),
        &format, false, 0, // 保留设备原生格式和默认缓冲容量。
    )?;
    Ok((
        Loopback {
            stream,
            packet: Packet::new(sample_kind, sample_rate, channels),
            channels,
            sample_rate,
            pid: None,
            device_name,
            follow_default,
            bound_device_id: if follow_default { Some(bound_id) } else { None },
            last_default_check: Instant::now(),
        },
        sample_kind,
    ))
}

/// 统一入口: 白名单 process 模式优先按 PID 精确环回; 失败 (旧系统/目标进程
/// 尚未建立音频流) 才回退输出设备全量环回, 并写一行日志明示降级。
fn open_loopback(
    target_pid: Option<u32>,
    device_id: &str,
) -> Result<(Loopback, &'static str), String> {
    if let Some(pid) = target_pid {
        match open_process_loopback(pid) {
            Ok(c) => return Ok((c, "进程环回")),
            Err(e) => {
                crate::vibration::vib_log(&format!(
                    "[AUDIO] 进程环回不可用 (pid={pid}): {e} → 回退输出设备环回(仅前台门控)"
                ));
            }
        }
    }
    let (c, kind) = open_device_loopback(device_id)?;
    let follow = c.follow_default;
    Ok((c, match (follow, kind) {
        (true, SampleKind::F32) => "默认设备环回/FLOAT32",
        (true, SampleKind::I16) => "默认设备环回/INT16",
        (true, SampleKind::I24Packed) => "默认设备环回/INT24",
        (true, SampleKind::I32) => "默认设备环回/INT32",
        (false, SampleKind::F32) => "指定设备环回/FLOAT32",
        (false, SampleKind::I16) => "指定设备环回/INT16",
        (false, SampleKind::I24Packed) => "指定设备环回/INT24",
        (false, SampleKind::I32) => "指定设备环回/INT32",
    }))
}

enum CaptureRead<'a> {
    Pcm(&'a [f32]),
    Empty,
    Spurious,
    Invalid,
}

impl Loopback {
    fn read(&mut self, period: Duration) -> Result<CaptureRead<'_>, String> {
        /* ★R2.21 默认模式跟随系统输出设备: 每 5s 比对一次 endpoint id。
         * 用户在系统里把声音从音响切到显示器 (或反过来) 后, 旧环回仍挂在旧设备上,
         * 会一直静默; 这里主动报错 → 引擎丢弃会话 → 5s 内用新默认设备重开。 */
        if self.follow_default && self.last_default_check.elapsed() >= Duration::from_secs(5) {
            self.last_default_check = Instant::now();
            if let Ok(e) = wasapi::DeviceEnumerator::new() {
                if let Ok(d) = e.get_default_device(wasapi::Direction::Render) {
                    if let Ok(id) = d.get_id() {
                        if self.bound_device_id.as_deref() != Some(id.as_str()) {
                            return Err(format!(
                                "系统默认输出设备已切换 ({} → {id})",
                                self.bound_device_id.as_deref().unwrap_or("(未知)")
                            ));
                        }
                    }
                }
            }
        }
        // wasapi 0.27 将带时长的 SILENT 包填零，所有模式按真实时长推进。
        // 它和无新 packet 是两件事，后者不能伪造新的有声帧。
        self.packet.bytes.clear();
        self.stream.capture.read_from_device_to_deque(&mut self.packet.bytes)
            .map_err(|e| format!("读取: {e}"))?;
        let has_packet = !self.packet.bytes.is_empty();
        if !self.stream.observe(period, has_packet) { return Ok(CaptureRead::Spurious); }
        Ok(match self.packet.decode() {
            Some([]) => CaptureRead::Empty,
            Some(data) => CaptureRead::Pcm(data),
            None => CaptureRead::Invalid,
        })
    }

    /// 调音不重开设备。只丢换代前已排队的包；无法清空就回退到重开，禁止无限追帧。
    fn discard_queued(&mut self) -> bool {
        for _ in 0..32 {
            self.packet.bytes.clear();
            if self.stream.capture.read_from_device_to_deque(&mut self.packet.bytes).is_err() {
                return false;
            }
            if self.packet.bytes.is_empty() { return true; }
        }
        false
    }
}

/// D 不做下混/声像。只在前两个声道上判定状态栏的 RMS，有明确声音时提前退出。
fn stereo_has_signal(data: &[f32], channels: usize) -> bool {
    let frames = (data.len() / channels).max(1) as f32;
    let (mut l, mut r) = (0.0, 0.0);
    for f in data.chunks_exact(channels) {
        l += f[0] * f[0];
        let right = if channels == 1 { f[0] } else { f[1] };
        r += right * right;
        if l + r > frames * 1e-10 { return true; }
    }
    (l / frames).sqrt() + (r / frames).sqrt() > 1e-5
}

const PACKET_GRACE: Duration = Duration::from_millis(40);

/// 引擎主循环：到包即醒，关闭/等设备时可由配置或自检主动唤醒。
fn engine_loop(state: Arc<AppState>) {
    // 先创建 guard，使采集对象先于 COM 释放。
    let _com = ComGuard::init();

    let mut capture: Option<Loopback> = None;
    let mut analyzer: Option<dsp::Analyzer> = None;
    let mut last_wl_check = Instant::now() - Duration::from_secs(1);
    let mut whitelisted = true;
    let mut last_window = -1isize;
    let mut last_list_epoch = 0;
    // ★v24.51 白名单目标 PID: None = 默认设备全量环回; Some = 按 PID 精确环回
    let mut wl_target_pid: Option<u32> = None;
    let mut bound_pid: Option<u32> = None;
    // ★v24.52 最近一次命中白名单的 PID + 时刻 (3s 宽限, 防 UAC/加载屏抖动)
    let mut whitelist = scope::AllowList::default();
    // 白名单判定签名 (只在变化时写日志, 避免 500ms 刷屏)
    let mut wl_sig = String::new();
    let mut last_data = Instant::now();
    let mut last_retry = Instant::now() - Duration::from_secs(10);
    // 每个 D 块发布前保护；A/B/C 仍每次计算后应用同一规则。
    let mut duty_guard = DutyGuard::new();
    let mut last_config_token = u64::MAX;
    let mut last_capture_seq = u64::MAX;
    let mut quieted = false;
    // 两次起振的间隔不等于声音到手柄的端到端延迟。
    let mut last_onset_ms: u64 = 0;
    let mut last_interval_log = 0u64;
    // ★v24.50.1 状态机日志: 状态翻转才记一行 (排查"引擎没反应"不再靠猜)
    let mut last_status = 255u8;

    loop {
        if state.should_exit() {
            state.audio_hap.output_arbiter.stop();
            state.audio_hap.set_idle(AUDIO_STATUS_OFF);
            return;
        }
        let ah: &AudioHapState = &state.audio_hap;
        let config_token = ah.audio_config_token();
        if !ah.audio_config_stable(config_token) {
            std::thread::sleep(Duration::from_millis(1));
            continue;
        }
        if last_config_token != config_token {
            let capture_seq = ah.capture_seq.load(Ordering::Relaxed);
            if !ah.audio_config_stable(config_token) { continue; }
            if last_capture_seq != capture_seq {
                // 音源、白名单、模式或实验开关变化：整代丢弃，含旧的 PID 宽限。
                capture = None;
                analyzer = None;
                whitelist = scope::AllowList::default();
                bound_pid = None;
                wl_target_pid = None;
                last_wl_check = Instant::now() - Duration::from_secs(1);
                last_retry = Instant::now() - Duration::from_secs(10);
                duty_guard = DutyGuard::new();
                last_capture_seq = capture_seq;
            } else if let Some(cap) = capture.as_mut() {
                if cap.discard_queued() {
                    if let Some(an) = &mut analyzer { an.clear_input(false); }
                } else {
                    capture = None;
                    analyzer = None;
                    last_retry = Instant::now() - Duration::from_secs(10);
                }
            }
            last_onset_ms = 0;
            quieted = false;
            last_config_token = config_token;
        }
        let mut audio_epoch = ah.output_arbiter.audio_epoch();
        if !ah.audio_config_stable(config_token) { continue; }

        // ── 马达自检脉冲 (退出检查之后，其余闸门之前) ──
        // 绕过 DSP/采集/WASAPI，直接写入马达贡献；连发暂停不影响自检。
        let sc_until = ah.self_check_until.load(Ordering::Relaxed);
        if sc_until != 0 {
            if crate::vibration::now_ms_u64() < sc_until {
                let motor_token = ah.motor_config_token();
                let ml = state.vibration_motor_l_gain.load(Ordering::Relaxed) as f32 / 100.0;
                let mr = state.vibration_motor_r_gain.load(Ordering::Relaxed) as f32 / 100.0;
                let l = (39321.0 * ml).clamp(0.0, 65535.0) as u16;
                let r = (39321.0 * mr).clamp(0.0, 65535.0) as u16;
                let _ = ah.submit_audio_block_checked(
                    audio_epoch, Contribution { left: l, right: r }, true, config_token, motor_token,
                );
                ah.status.store(AUDIO_STATUS_RUNNING, Ordering::Relaxed);
                log_status_change(ah, &mut last_status);
                log_throttled(&format!("[AUDIO] 自检脉冲直写: L={l} R={r} (绕过 DSP)"));
                std::thread::sleep(Duration::from_millis(10));
                continue;
            }
            ah.self_check_until.store(0, Ordering::Relaxed);
            ah.publish_audio_idle_block(audio_epoch, config_token); // 脉冲结束归零
            // 自检期间未消费的旧包不能在自检结束时补振。
            if capture.as_mut().is_some_and(|c| !c.discard_queued()) {
                capture = None;
                last_retry = Instant::now() - Duration::from_secs(10);
            }
            analyzer = None;
        }

        // ── 闸门 1: 总开关 (关 = 完全空转, 零副作用) ──
        if !ah.is_enabled() {
            capture = None;
            analyzer = None;
            ah.invalidate_audio_output_checked(AUDIO_STATUS_OFF, audio_epoch, config_token);
            log_status_change(ah, &mut last_status);
            ah.wait_for_change(Duration::from_millis(200));
            continue;
        }
        /* ── 闸门 2: ★v24.52 音频专属白名单 ──
         *  关  = 全局听 (玩家可完全不启用), 零进程判定开销;
         *  开  = 条目**默认复用连发白名单**(只读快照), 也可切换成本页自定义列表;
         *        列表为空 = 不做过滤 (只提示), 绝不静默全拒。
         *  v24.51 把音频白名单做成"独立空列表 + fail-closed", 玩家一开就永远
         *  "等待白名单游戏" —— 这就是"开白名单后只有音频震动失效"的真正根因。 */
        if ah.whitelist_enabled.load(Ordering::Relaxed) {
            // 前台切换或重载时马上判定，不必再等 500ms；同一窗口仍节流重查。
            let hwnd = AppState::foreground_hwnd();
            let list_epoch = state.config_epoch();
            if hwnd != last_window || list_epoch != last_list_epoch
                || last_wl_check.elapsed() >= Duration::from_millis(500)
            {
                last_window = hwnd;
                last_list_epoch = list_epoch;
                last_wl_check = Instant::now();
                let (entries, source) = if ah.whitelist_source_macro.load(Ordering::Relaxed) {
                    (state.process_whitelist_snapshot(), "连发白名单")
                } else {
                    (
                        ah.whitelist_processes
                            .lock()
                            .map(|g| g.clone())
                            .unwrap_or_default(),
                        "自定义",
                    )
                };
                let info = if entries.is_empty() { None } else { state.foreground_probe_cached() };
                whitelist.set_simple(state.simple_game_match());
                let pid_hit = whitelist.target(
                    &entries,
                    info.as_ref().map(|f| f.pid),
                    info.as_ref().and_then(|f| f.name.as_deref()),
                    info.as_ref().and_then(|f| f.path.as_deref()),
                    Instant::now(),
                );
                let allowed = entries.is_empty() || pid_hit.is_some();
                if allowed && !whitelisted {
                    // 非按进程环回时绑定 PID 一直是 None，重新获准也应立即重开。
                    last_retry = Instant::now() - Duration::from_secs(10);
                }
                whitelisted = allowed;
                wl_target_pid = if ah.whitelist_mode_process.load(Ordering::Relaxed) {
                    pid_hit
                } else {
                    None
                };
                let (fg_text, note) = match info {
                    Some(f) => (f.path.or(f.name).unwrap_or_default(), f.note),
                    None if entries.is_empty() => (String::new(), String::new()),
                    None => (String::new(), "拿不到前台窗口".to_string()),
                };
                // 遥测 + 判定变化时写一行 (排查白名单不再靠猜)
                if let Ok(mut t) = ah.telemetry.try_lock() {
                    t.wl_entries = entries.len();
                    t.wl_source = if entries.is_empty() {
                        format!("{source}(空 → 未过滤)")
                    } else {
                        source.to_string()
                    };
                    t.wl_foreground = fg_text.clone();
                    t.wl_matched = whitelisted;
                    t.wl_error = note.clone();
                }
                let policy = if state.simple_game_match() { "文件名" } else { "精细" };
                let sig = format!("{source}|{policy}|{pid_hit:?}|{}|{whitelisted}|{fg_text}", entries.len());
                if sig != wl_sig {
                    wl_sig = sig;
                    crate::vibration::vib_log(&format!(
                        "[AUDIO] 白名单: 来源={source} 匹配={policy} PID={pid_hit:?} 条目={} 前台={} 判定={}{}",
                        entries.len(),
                        if fg_text.is_empty() { "(未知)" } else { &fg_text },
                        if whitelisted { "通过" } else { "拦截" },
                        if note.is_empty() {
                            String::new()
                        } else {
                            format!(" ({note})")
                        }
                    ));
                }
            }
            if !whitelisted {
                capture = None;
                analyzer = None;
                bound_pid = None;
                ah.invalidate_audio_output_checked(AUDIO_STATUS_WAIT_GAME, audio_epoch, config_token);
                log_status_change(ah, &mut last_status);
                ah.wait_for_change(Duration::from_millis(50));
                continue;
            }
        } else {
            whitelisted = true;
            wl_target_pid = None;
            if wl_sig != "off" {
                wl_sig = "off".to_string();
                if let Ok(mut t) = ah.telemetry.try_lock() {
                    t.wl_source = "未启用 (全局听)".to_string();
                    t.wl_entries = 0;
                    t.wl_matched = true;
                    t.wl_foreground.clear();
                    t.wl_error.clear();
                }
            }
        }
        // 白名单应用切换 (或关闭白名单) → 丢弃旧采集会话, 立即按新目标重开
        if bound_pid != wl_target_pid {
            let Some(epoch) = ah.invalidate_audio_output_checked(
                AUDIO_STATUS_WAIT_SOUND, audio_epoch, config_token,
            ) else { continue; };
            audio_epoch = epoch;
            duty_guard = DutyGuard::new();
            capture = None;
            analyzer = None;
            bound_pid = wl_target_pid;
            last_retry = Instant::now() - Duration::from_secs(10);
        }

        // ── 设备管理 (失败 5s 重试; 拔插自愈) ──
        if capture.is_none() {
            let Some(epoch) = ah.invalidate_audio_output_checked(
                AUDIO_STATUS_NO_DEVICE, audio_epoch, config_token,
            ) else { continue; };
            audio_epoch = epoch;
            if last_retry.elapsed() < Duration::from_secs(5) {
                ah.wait_for_change(Duration::from_millis(200));
                continue;
            }
            log_status_change(ah, &mut last_status);
            last_retry = Instant::now();
            // ★R2.21 读本次配置的目标设备 id (配置变化已在本循环开头触发重建)。
            let device_id = ah.capture_device_id();
            match open_loopback(
                wl_target_pid,
                &device_id,
            ) {
                Ok((c, source)) => {
                    let degraded = wl_target_pid.is_some() && c.pid.is_none();
                    if let Ok(mut t) = ah.telemetry.try_lock() {
                        t.wl_degraded = degraded;
                    }
                    crate::vibration::vib_log(&format!(
                        "[AUDIO] 环回采集已启动 ({}Hz {}ch, {}, {}{}{}){}",
                        c.sample_rate,
                        c.channels,
                        c.stream.timing(),
                        source,
                        c.pid.map(|p| format!(", pid={p}")).unwrap_or_default(),
                        if c.device_name.is_empty() {
                            String::new()
                        } else {
                            format!(", 设备={}", c.device_name)
                        },
                        if degraded {
                            " [降级] 进程环回不可用, 可能因为游戏以管理员运行/旧系统"
                        } else {
                            ""
                        }
                    ));
                    last_data = Instant::now();
                    quieted = false;
                    capture = Some(c);
                }
                Err(e) => {
                    log_throttled(&format!("[AUDIO] 环回打开失败: {e}"));
                    ah.wait_for_change(Duration::from_millis(200));
                    continue;
                }
            }
        }
        // ── 采集 + 分析 ──
        let params = EngineParams::load(ah);
        let test = ah.separation_test.load(Ordering::Relaxed);
        if !ah.audio_config_stable(config_token) { continue; }
        let Some(cap) = capture.as_mut() else { continue; };
        let ch = cap.channels;
        let is_d = params.algorithm_mode == crate::state::audio_state::AUDIO_ALGO_D;
        let an = analyzer.get_or_insert_with(|| {
            dsp::Analyzer::with_test(cap.sample_rate as f32, params.algorithm_mode, test)
        });
        let period = Duration::from_millis(if is_d { 8 } else { 10 });
        match cap.read(period) {
            Ok(CaptureRead::Pcm(data)) => {
                last_data = Instant::now();
                quieted = false;
                let (pan, signal) = if is_d {
                    ((1.0, 1.0), stereo_has_signal(data, ch))
                } else {
                    an.push_interleaved(data, ch)
                };
                finish_tick(
                    &state, an, &pan, signal, is_d.then_some((data, ch)),
                    &mut last_onset_ms, &mut last_interval_log,
                    &params, audio_epoch, config_token, &mut duty_guard,
                );
            }
            Ok(CaptureRead::Spurious) => {}
            Ok(CaptureRead::Empty) => {
                // D 空队列立即发布零，原版部分窗口与 core 冻结；不补造 PCM。
                // ABC 短暂缺包保持当前输出，绝不重复激励最后一帧；断流只清一次。
                let gap = !is_d && !quieted && last_data.elapsed() >= PACKET_GRACE;
                if gap {
                    // 归零不依赖倍率快照；即使本 tick 正好在改马达倍率也不能悬挂旧输出。
                    ah.publish_audio_idle_block(audio_epoch, config_token);
                    duty_guard.apply(crate::vibration::now_ms_u64(), Contribution::ZERO);
                    an.clear_input(true);
                    quieted = true;
                }
                if is_d || gap || (quieted && (an.calibrating()
                    || params.calibrate_until_ms > crate::vibration::now_ms_u64()))
                {
                    finish_tick(
                        &state, an, &(1.0, 1.0), false, None,
                        &mut last_onset_ms, &mut last_interval_log,
                        &params, audio_epoch, config_token, &mut duty_guard,
                    );
                }
            }
            Ok(CaptureRead::Invalid) => {
                an.clear_input(false);
                quieted = true;
                ah.invalidate_audio_output_checked(AUDIO_STATUS_WAIT_SOUND, audio_epoch, config_token);
                log_throttled("[AUDIO] 丢弃异常 PCM 包，已清除上一次的音频震动");
            }
            Err(e) => {
                // 设备失效 (拔出/格式变化): 立即静音，不让上一帧非零值挂到 200ms 重试。
                // 只清音频通道，不触碰 DLL/马达事件通道。
                ah.invalidate_audio_output_checked(AUDIO_STATUS_NO_DEVICE, audio_epoch, config_token);
                log_status_change(ah, &mut last_status);
                log_throttled(&format!("[AUDIO] 采集异常: {e} (5s 后重试)"));
                capture = None;
                analyzer = None;
            }
        }

        // 保护已在每次发布前应用，此处只在锁外记录状态。
        if duty_guard.is_capped(crate::vibration::now_ms_u64()) && duty_guard.take_log_once() {
            crate::vibration::vib_log("[AUDIO] 占空比保护: 持续高输出 10s → 限幅 60% 持续 5s");
        }

        log_status_change(ah, &mut last_status);
        if let Some(cap) = capture.as_mut() {
            cap.stream.wait();
        }
    }
}

/// ★v24.50.1: 状态翻转时记一行日志 (状态本身不常变, 天然节流)。
fn log_status_change(ah: &AudioHapState, last: &mut u8) {
    let s = ah.status.load(Ordering::Relaxed);
    if s != *last {
        *last = s;
        crate::vibration::vib_log(&format!("[AUDIO] 状态 -> {}", audio_status_name(s)));
    }
}

/// 单个 tick 的收尾: 处理 DSP → 写输出原子量 + 遥测 + 起振自证日志。
fn finish_tick(
    state: &Arc<AppState>,
    an: &mut dsp::Analyzer,
    pan: &(f32, f32),
    signal: bool,
    d_pcm: Option<(&[f32], usize)>,
    last_onset_ms: &mut u64,
    last_interval_log: &mut u64,
    params: &EngineParams,
    audio_epoch: Epoch,
    config_token: u64,
    duty_guard: &mut DutyGuard,
) {
    let ah = &state.audio_hap;
    if !ah.audio_config_stable(config_token) || state.should_exit() { return; }
    let now = crate::vibration::now_ms_u64();
    let motor_token = ah.motor_config_token();
    if !ah.motor_config_stable(motor_token) { return; }
    // ★C 模式: 左右平衡系数给 C 事件级声道路由 (B 的最终 pan 乘法保持不变)
    an.set_pan(pan.0, pan.1);

    /* ★D 模式：独立原版 Xbox 路径。
     * 完全跳过 B/C 的 FFT 频带映射、Smart、公共 gamma、公共 attack/release/deadzone。
     * 这里只处理原始 PCM 的 8ms 块 RMS，输出直接来自 XboxChannel。 */
    let is_d = params.algorithm_mode == crate::state::audio_state::AUDIO_ALGO_D;
    let out = if is_d {
        let (data, channels) = d_pcm.unwrap_or((&[], 0));
        // 入口 Packet::decode 已校验整包；DMode 仍单独保护公开的离线 PCM 入口。
        if data.is_empty() || channels == 0 {
            duty_guard.apply(now, Contribution::ZERO);
            ah.publish_audio_idle_block(audio_epoch, config_token);
        }
        let motor_l = state.vibration_motor_l_gain.load(Ordering::Relaxed);
        let motor_r = state.vibration_motor_r_gain.load(Ordering::Relaxed);
        an.process_d_pcm_with_callback(params, data, channels, &mut |left, right| {
            if state.should_exit() { return; }
            let value = scale_d_output(
                left, right, params.master, params.low, params.high, motor_l, motor_r,
            );
            let value = duty_guard.apply(crate::vibration::now_ms_u64(), value);
            let _ = ah.submit_audio_block_checked(audio_epoch, value, true, config_token, motor_token);
        })
    } else {
        an.process(now, params)
    };

    /* 立体声平衡系数：只用于 B/C 的旧路径。D 的左右来自原始 L/R RMS，
     * 再乘采集层 pan 会是二次声像；D 分支固定 1.0/1.0。
     * master/low/high 是 D 的用户输出倍率，只在这里乘一次。 */
    let (level_l, level_r) = if is_d {
        let master = params.master as f32 / 100.0;
        let low = params.low as f32 / 100.0;
        let high = params.high as f32 / 100.0;
        (
            (out.level_l * master * low).clamp(0.0, 1.0),
            (out.level_r * master * high).clamp(0.0, 1.0),
        )
    } else {
        (
            (out.level_l * pan.0.clamp(0.6, 1.4)).clamp(0.0, 1.0),
            (out.level_r * pan.1.clamp(0.6, 1.4)).clamp(0.0, 1.0),
        )
    };

    // D 已逐块发布；不得在末尾再次发送末块。ABC 保留每轮计算结果。
    if !is_d {
        let ml = state.vibration_motor_l_gain.load(Ordering::Relaxed) as f32 / 100.0;
        let mr = state.vibration_motor_r_gain.load(Ordering::Relaxed) as f32 / 100.0;
        let value = Contribution {
            left: (level_l * ml * 65535.0).clamp(0.0, 65535.0) as u16,
            right: (level_r * mr * 65535.0).clamp(0.0, 65535.0) as u16,
        };
        let value = duty_guard.apply(now, value);
        let _ = ah.submit_audio_block_checked(audio_epoch, value, false, config_token, motor_token);
    }
    if !ah.audio_config_stable(config_token) || state.should_exit() { return; }
    /* ★v24.51: "运行中" 必须真有信号。旧实现无条件写 RUNNING, 导致"引擎正常"
     * 的假象 —— 实际 out 恒 0, 日志里连 [XW] NO-PAD 都不会出现。 */
    ah.status.store(
        if signal {
            AUDIO_STATUS_RUNNING
        } else {
            AUDIO_STATUS_WAIT_SOUND
        },
        Ordering::Relaxed,
    );

    // 电平从低跳到高视为一次起振，只能反映相邻起振间隔。
    let hit = (level_l > 0.30 && out.prev_l <= 0.15) || (level_r > 0.30 && out.prev_r <= 0.15);
    if hit {
        let interval = now.saturating_sub(*last_onset_ms);
        if *last_onset_ms != 0
            && interval <= 200
            && now.saturating_sub(*last_interval_log) > 1000
        {
            *last_interval_log = now;
            crate::vibration::vib_log(&format!(
                "[AUDIO] 相邻起振间隔 {interval}ms"
            ));
        }
        *last_onset_ms = now;
    }

    // 校准结果 (引擎产出建议门槛; GUI 取走后写入滑条)
    if let Some(v) = out.calibrated {
        if ah.publish_calibration_result(v, config_token) {
            crate::vibration::vib_log(&format!(
                "[AUDIO] 屏蔽校准完成: 建议门槛 {v} (音频页可一键应用)"
            ));
        }
    }

    // 遥测 (GUI 读; 拿不到锁就跳过, 不阻塞引擎)
    if let Ok(mut t) = ah.telemetry.try_lock() {
        t.bands = out.bands;
        t.band_peak = out.band_peak;
        t.level_l = level_l;
        t.level_r = level_r;
        t.mode = out.mode;
        t.noise_floor = out.noise_floor;
        t.transient = out.transient;
        t.threshold_eff = out.threshold_eff;
        t.smart_active = out.smart_active;
        t.smart_proximity = out.smart_proximity;
        t.smart_pitch = out.smart_pitch;
        t.smart_duration_ms = out.smart_duration_ms;
        t.c_active = out.c_active;
        t.c_music = out.c_music;
        t.c_conf = out.c_conf;
        t.c_music_state = out.c_music_state;
        t.c_beat_lock = out.c_beat_lock;
        t.c_event_state = out.c_event_state;
        t.c_degraded = out.c_degraded;
        if hit {
            t.last_onset_ms = now;
        }
    }
}

/// 秒级节流日志 (复用 vibe: 简单静态槽)。
fn log_throttled(msg: &str) {
    use std::sync::atomic::AtomicU64;
    static LAST: AtomicU64 = AtomicU64::new(0);
    let now = crate::vibration::now_ms_u64();
    if now.saturating_sub(LAST.load(Ordering::Relaxed)) > 1000 {
        LAST.store(now, Ordering::Relaxed);
        crate::vibration::vib_log(msg);
    }
}

/// 状态名再导出 (GUI 用; 保持模块边界)。
pub fn status_name(status: u8) -> &'static str {
    audio_status_name(status)
}
