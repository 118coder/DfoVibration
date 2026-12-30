//! ★v24.60 音频震动模式 —— 运行态容器 (原子量 + 遥测)。
//!
//! 设计 (与宿主线程模型一致, 勿引入新 channel 语义):
//! - 音频引擎直接提交给输出仲裁，不再等震动线程的下一轮；GUI 只读遥测。
//! - 默认全零 = 功能关闭 → 震动管线在关闭态下行为与旧版逐字节一致
//!   (audio_out 恒 0, max 合并后不改变任何 DLL 事件输出);
//! - 参数镜像进原子量, reload_config 逐项 store, 引擎每 tick 读取 (无锁热路径)。
//!
//! ★v24.60: 删除 YAMNet (sem) / MRX (sep) AI 层的全部字段; 参数集改为融合引擎
//! (xbox6 骨架 + AudioVibration 映射) 的直译, 默认值取内置预设第一档「清晰音效」。

use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::Mutex;

/// 引擎状态机 (`status` 原子量的取值, GUI 显示用)。
pub const AUDIO_STATUS_OFF: u8 = 0; // 总开关关
pub const AUDIO_STATUS_WAIT_GAME: u8 = 1; // 白名单开启但前台不在白名单
pub const AUDIO_STATUS_NO_DEVICE: u8 = 2; // 无音频设备/环回初始化失败 (5s 重试)
pub const AUDIO_STATUS_WAIT_SOUND: u8 = 3; // 环回静默 (系统无播放, WASAPI 环回不推进)
pub const AUDIO_STATUS_RUNNING: u8 = 4; // 运行中
pub const AUDIO_STATUS_PAUSED: u8 = 5; // 暂停 (切换键; 马达归零)

/// 状态码 → 中文文案 (纯函数, GUI 与日志共用)。
pub fn audio_status_name(status: u8) -> &'static str {
    match status {
        AUDIO_STATUS_OFF => "已关闭",
        AUDIO_STATUS_WAIT_GAME => "等待白名单游戏",
        AUDIO_STATUS_NO_DEVICE => "无音频设备",
        AUDIO_STATUS_WAIT_SOUND => "等待声音",
        AUDIO_STATUS_RUNNING => "运行中",
        AUDIO_STATUS_PAUSED => "已暂停",
        _ => "未知",
    }
}

// 编号、解析和显示字母取自配置契约，保留原来的公共路径。
pub use crate::config::audio_snapshot::{
    AUDIO_ALGO_A, AUDIO_ALGO_B, AUDIO_ALGO_C, AUDIO_ALGO_D, AUDIO_ALGO_E,
    algorithm_mode_name, resolve_algorithm_mode,
};

/// 只有 A/B/C 的频谱分析器能产生自动校准结果。
pub const fn supports_audio_calibration(mode: u8) -> bool {
    matches!(mode, AUDIO_ALGO_A | AUDIO_ALGO_B | AUDIO_ALGO_C)
}

/// GUI 遥测 (引擎 try_lock 写, GUI try_lock 读; 拿不到锁跳过本帧, 永不阻塞)。
#[derive(Debug, Clone, Default)]
pub struct AudioTelemetry {
    /// 5 显示频带平滑 RMS (旧归一化口径 0..~1): [超低 20-80, 低 80-250, 中 250-2k, 高 2k-8k, 超高 8k+] Hz
    pub bands: [f32; 5],
    /// 频带峰值保持 (可视化慢落)
    pub band_peak: [f32; 5],
    /// 引擎目标输出 (0..1, 未乘马达增益; GUI 电平条)
    pub level_l: f32,
    pub level_r: f32,
    /// 最近一次输出起振时刻 (now_ms_u64; 0 = 从未; 频谱闪色用)
    pub last_onset_ms: u64,
    /// ★v24.60 内容判定 (mapping::MODE_*): 0=游戏 1=BGM 2=人声/细节 3=安静
    pub mode: u8,
    /// 噪声底 (int16 尺度; 自适应门槛的基准)
    pub noise_floor: f32,
    /// 瞬态均线 0..1 (爆发度; BGM 段鼓点脉冲的驱动源)
    pub transient: f32,
    /// 本 tick 生效门槛 (int16 尺度; GUI 显示"为什么不震")
    pub threshold_eff: f32,
    // ── 白名单可观测性 (排查"开了白名单就没震动"不再靠猜) ──
    /// 当前生效的白名单条目数 (0 = 未过滤)
    pub wl_entries: usize,
    /// 条目来源: "连发白名单" / "自定义" / "空(未过滤)"
    pub wl_source: String,
    /// 当前前台进程 (完整路径优先, 拿不到路径时只有进程名)
    pub wl_foreground: String,
    /// 前台进程是否命中白名单
    pub wl_matched: bool,
    /// 进程环回是否降级成了默认设备环回 (管理员权限/旧系统常见)
    pub wl_degraded: bool,
    /// 最近一次进程信息获取失败原因 (空 = 正常)
    pub wl_error: String,
    // ── ★AI 智能增强 (B 模式) 实时反馈 ──
    /// 增强层是否生效 (A 模式恒 false)
    pub smart_active: bool,
    /// 距离感 0..1 (1=近, 0=远)
    pub smart_proximity: f32,
    /// 音高 0..1 (0=低沉, 1=尖锐)
    pub smart_pitch: f32,
    /// 估算的震动持续时间 ms (近短远长)
    pub smart_duration_ms: f32,
    // ── ★C 模式 (B 下一代事件层) 实时反馈 ──
    /// C 层本 tick 是否实际参与输出 (mode=C 且未旁路)
    pub c_active: bool,
    /// BGM 背景置信度原始分 0..1 (多证据组合, 文档 C_music_raw)
    pub c_music: f32,
    /// 综合置信度 0..1 (证据一致性加权, 文档 C_conf)
    pub c_conf: f32,
    /// 音乐门控状态 (0=未判定 1=过渡 2=BGM 锁定)
    pub c_music_state: u8,
    /// 节拍锁是否建立 (周期稳定 + 相关达标)
    pub c_beat_lock: bool,
    /// 事件状态机 (0=空闲 1=起振 2=保持 3=释放)
    pub c_event_state: u8,
    /// C 层是否处于故障旁路 (自动降级到 B)
    pub c_degraded: bool,
}

/// 音频震动运行态 (AppState 持有)。
pub struct AudioHapState {
    /// 总开关 (配置镜像; 关 = 引擎闲置 + 输出归零, 主模式/DLL 模式零影响)
    pub enabled: AtomicBool,
    // ── 融合引擎参数 (reload_config 镜像; 引擎每 tick 读; 默认值 = 预设「清晰音效」) ──
    pub master_gain: AtomicU32, // % 0..=150 全局总强度
    pub low_gain: AtomicU32,    // % 低频量感 (左马达)
    pub high_gain: AtomicU32,   // % 高频量感 (右马达)
    /// E 影音模式三条频段轨道。和 low_gain/high_gain 的左右马达倍率分开。
    pub cinema_low_gain: AtomicU32,
    pub cinema_mid_gain: AtomicU32,
    pub cinema_high_gain: AtomicU32,
    pub punch_pct: AtomicU32,   // 0..=200 打击对比度 (幂律 gamma)
    pub mask_threshold: AtomicU32, // 屏蔽门槛 (int16 尺度 0..=1200)
    pub adaptive_threshold: AtomicBool, // 自适应底噪
    pub auto_profile: AtomicBool,       // 智能识别 (音乐/人声/安静)
    pub music_mask_pct: AtomicU32,      // 0..=100 BGM 段压制
    pub quiet_mask: AtomicBool,         // 安静段静音
    pub rhythm_pct: AtomicU32,          // 0..=100 节奏力度
    pub texture_pct: AtomicU32,         // 0..=100 细腻麻感
    pub attack_pct: AtomicU32,          // 5..=90 响应速度
    pub release_pct: AtomicU32,         // 2..=60 余韵
    pub dead_zone_pct: AtomicU32,       // 0..=20 死区
    pub map_max: AtomicU32,             // 满量程 (int16 尺度 500..=12000)
    pub dual_motor: AtomicBool,         // 双马达分频
    pub vocal_only: AtomicBool,         // 只跟人声 (双马达关闭时)
    pub bass_high_hz: AtomicU32,        // 低频带上限 Hz 200..=1000
    pub vocal_low_hz: AtomicU32,        // 人声带下限 Hz 300..=1500
    pub vocal_high_hz: AtomicU32,       // 人声带上限 Hz 1500..=8000
    /// 自动屏蔽校准截止时刻 (now_ms 口径; 0 = 不在校准中)
    pub calibrate_until: AtomicU64,
    /// 校准结果 (引擎写建议门槛; 0 = 无待取结果; GUI 取走后清零)
    pub calib_result: AtomicU32,
    /// ★v24.50.1 遗留别名 (默认 false; 与 whitelist_enabled 取或)
    pub whitelist_filter: AtomicBool,
    // ── ★v24.51 音频专属白名单 (与连发 process_whitelist 完全独立) ──
    /// 白名单总开关: 关 = 全局听 (玩家可不启用该机制)
    pub whitelist_enabled: AtomicBool,
    /// 白名单条目 (配置镜像, 500ms 刷新一次; 空 = 不过滤)
    pub whitelist_processes: Mutex<Vec<String>>,
    /// true = 按 PID 精确环回; false = 前台门控 + 默认设备全量环回
    pub whitelist_mode_process: AtomicBool,
    /// ★v24.52 条目来源: true = 复用连发白名单 (默认), false = 本页自定义列表
    pub whitelist_source_macro: AtomicBool,
    /// 兼容旧字段；Windows 进程监听必须包含目标树，false 会排除目标。
    pub whitelist_include_tree: AtomicBool,
    // ── ★AI 智能增强 (B 模式) 参数镜像 ──
    /// false=A 经典 / true=B AI 智能 (唯一权威开关)
    pub smart_enabled: AtomicBool,
    /// 增强强度 % 0..=100 (0 = 等同 A 模式)
    pub smart_strength: AtomicU32,
    /// 持续时间/收尾影响 % 0..=100
    pub smart_duration: AtomicU32,
    // ── ★C/D 模式 参数镜像 ──
    /// 音频算法模式 (A–E，由 audio_algorithm_mode + smart_enabled 解析)
    pub algorithm_mode: AtomicU8,
    /// 当前模式的实验开关，和模式一起在配置代际内发布。
    pub separation_test: AtomicBool,
    /// 稳定 D 身份：0..6 对应七档，255 为未知/未迁移旧配置。
    pub d_profile_id: AtomicU8,
    /// 0 保留旧原生参数，1 为新版内置档。
    pub d_profile_revision: AtomicU8,
    /// C 事件层增强 % 0..=100 (0 = 整层旁路 = 无损回 B)
    pub c_upgrade: AtomicU32,
    /// BGM 持续层抑制 % 0..=100 (MUSIC_LOCK 时生效)
    pub c_sustain_suppress: AtomicU32,
    /// BGM 筛选开关 (false = 只做事件增强)
    pub c_bgm_filter: AtomicBool,
    /// 马达自检脉冲截止时刻 (now_ms_u64 口径, 0 = 无)
    pub self_check_until: AtomicU64,
    // ── 输出 (引擎写, 震动线程合流读; 关闭/暂停/静默时恒 0) ──
    pub out_l: AtomicU16,
    pub out_r: AtomicU16,
    pub status: AtomicU8,
    /// ★统一出口仲裁: 音频块与游戏 tick 的唯一汇合点。锁覆盖
    /// epoch/stopped 校验 → 贡献记录 → max 合成 → 发送决策 → XInput 写出。
    /// 音频边界只失效 audio；游戏边界只失效 game；stop 永久生效。
    pub(crate) output_arbiter: crate::vibration::core::OutputArbiter,
    /// 音频配置发布序号 (奇=写入中, 偶=稳定)。引擎批次读它判断参数快照是否一致。
    pub(crate) audio_config_seq: AtomicU64,
    /// 仅音源、开关、模式等硬边界递增；调音仍换配置代，但不用重扫、重开设备。
    pub(crate) capture_seq: AtomicU64,
    /// 仅在关闭/等前台/等设备时用，采集热路径不抢这把锁。
    idle_wake: (Mutex<bool>, std::sync::Condvar),
    /// 音频配置写入串行锁: 多 writer (启动/reload/GUI) 不得交错把奇数翻回偶数。
    audio_config_write: Mutex<()>,
    /// 游戏震动配置中“马达倍率段”的发布序号 (奇=写入中, 偶=稳定)。
    /// 音频回调读取 motor_l/r 前捕获；变化只拒绝当前块，不清理已有音频贡献。
    motor_config_seq: AtomicU64,
    /// ★R2.21 采集输出设备 endpoint id (空 = 跟随系统默认设备)。
    /// 与 audio_config_seq 同一写入边界发布; 采集线程每 tick 读一次, 变了就重建环回。
    pub(crate) capture_device_id: Mutex<String>,
    /// 遥测 (Mutex 因含 String/Vec; 引擎与 GUI 都 try_lock)
    pub telemetry: Mutex<AudioTelemetry>,
}

impl Default for AudioHapState {
    fn default() -> Self {
        // 默认值 = 内置预设第一档「清晰音效」(用户实机调校)。
        let g = &crate::audio_haptics::mapping::PRESETS[0];
        Self {
            enabled: AtomicBool::new(false),
            master_gain: AtomicU32::new(g.master_gain_pct),
            low_gain: AtomicU32::new(g.low_gain_pct),
            high_gain: AtomicU32::new(g.high_gain_pct),
            cinema_low_gain: AtomicU32::new(crate::config::DEFAULT_CINEMA_LOW_GAIN_PCT),
            cinema_mid_gain: AtomicU32::new(crate::config::DEFAULT_CINEMA_MID_GAIN_PCT),
            cinema_high_gain: AtomicU32::new(crate::config::DEFAULT_CINEMA_HIGH_GAIN_PCT),
            punch_pct: AtomicU32::new(g.punch_pct),
            mask_threshold: AtomicU32::new(g.mask_threshold),
            adaptive_threshold: AtomicBool::new(g.adaptive_threshold),
            auto_profile: AtomicBool::new(g.auto_profile),
            music_mask_pct: AtomicU32::new(g.music_mask_pct),
            quiet_mask: AtomicBool::new(g.quiet_mask),
            rhythm_pct: AtomicU32::new(g.rhythm_pct),
            texture_pct: AtomicU32::new(g.texture_pct),
            attack_pct: AtomicU32::new(g.attack_pct),
            release_pct: AtomicU32::new(g.release_pct),
            dead_zone_pct: AtomicU32::new(g.dead_zone_pct),
            map_max: AtomicU32::new(g.map_max),
            dual_motor: AtomicBool::new(g.dual_motor),
            vocal_only: AtomicBool::new(g.vocal_only),
            bass_high_hz: AtomicU32::new(g.bass_high_hz),
            vocal_low_hz: AtomicU32::new(g.vocal_low_hz),
            vocal_high_hz: AtomicU32::new(g.vocal_high_hz),
            calibrate_until: AtomicU64::new(0),
            calib_result: AtomicU32::new(0),
            whitelist_filter: AtomicBool::new(false),
            whitelist_enabled: AtomicBool::new(false),
            whitelist_processes: Mutex::new(Vec::new()),
            whitelist_mode_process: AtomicBool::new(true),
            whitelist_source_macro: AtomicBool::new(true),
            whitelist_include_tree: AtomicBool::new(true),
            smart_enabled: AtomicBool::new(false),
            smart_strength: AtomicU32::new(70),
            smart_duration: AtomicU32::new(70),
            algorithm_mode: AtomicU8::new(AUDIO_ALGO_A),
            separation_test: AtomicBool::new(false),
            d_profile_id: AtomicU8::new(255),
            d_profile_revision: AtomicU8::new(0),
            c_upgrade: AtomicU32::new(70),
            c_sustain_suppress: AtomicU32::new(90),
            c_bgm_filter: AtomicBool::new(true),
            self_check_until: AtomicU64::new(0),
            out_l: AtomicU16::new(0),
            out_r: AtomicU16::new(0),
            status: AtomicU8::new(AUDIO_STATUS_OFF),
            output_arbiter: crate::vibration::core::OutputArbiter::production(),
            audio_config_seq: AtomicU64::new(0),
            capture_seq: AtomicU64::new(0),
            idle_wake: (Mutex::new(false), std::sync::Condvar::new()),
            audio_config_write: Mutex::new(()),
            motor_config_seq: AtomicU64::new(0),
            capture_device_id: Mutex::new(String::new()),
            telemetry: Mutex::new(AudioTelemetry::default()),
        }
    }
}

impl AudioHapState {
    /// 总开关 (廉价读)。
    #[inline]
    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    /// 当前马达输出电平 (震动线程合流用)。关闭语义由引擎保证 (恒 0)。
    #[inline]
    pub fn output(&self) -> (u16, u16) {
        (
            self.out_l.load(Ordering::Relaxed),
            self.out_r.load(Ordering::Relaxed),
        )
    }

    /// 更新显示/状态并归零电平条 —— **不触碰仲裁输出**。
    ///
    /// 输出清理一律走 `invalidate_audio_output`（同锁 clear+dispatch）或在引擎
    /// 本批 `publish_audio_idle_block(epoch, token)` 中进行，避免旧调用把新代音频清零。
    pub fn set_idle(&self, status: u8) {
        self.out_l.store(0, Ordering::Relaxed);
        self.out_r.store(0, Ordering::Relaxed);
        self.status.store(status, Ordering::Relaxed);
        if let Ok(mut t) = self.telemetry.try_lock() {
            t.level_l = 0.0;
            t.level_r = 0.0;
            t.smart_active = false;
            t.smart_duration_ms = 0.0;
        }
    }

    /// 本批空包 audio=0 发布：使用**本批捕获的 epoch + config token**，
    /// 不读取最新 epoch（防止旧批次空包清掉新配置的音频）。
    pub fn publish_audio_idle_block(&self, epoch: u64, token: u64) {
        let _ = self.output_arbiter.submit_audio_checked_display(
            epoch,
            crate::vibration::output::Contribution::ZERO,
            false,
            /* 锁内实时检查（不能先算 bool 缓存），配置写入中直接拒绝。 */
            &|| self.audio_config_stable(token),
            Some((&self.out_l, &self.out_r)),
        );
    }

    /// 音频块提交（D per-block / A/B/C 每 tick）。guard 在仲裁锁内检查
    /// `epoch` + 本批 config token，旧批次/配置写入中直接 RejectedEpoch。
    pub fn submit_audio_block(
        &self,
        epoch: u64,
        value: crate::vibration::output::Contribution,
        force: bool,
        token: u64,
    ) -> crate::vibration::output::SubmitOutcome {
        /* 兼容入口: motor token 在调用瞬间取，不是批次快照；生产音频线程应使用
         * `submit_audio_block_checked` 并在本轮读 motor 倍率前捕获 motor_token。 */
        self.submit_audio_block_checked(epoch, value, force, token, self.motor_config_token())
    }

    /// 音频块提交（audio token + motor token 双锁内实时守卫）。
    pub fn submit_audio_block_checked(
        &self,
        epoch: u64,
        value: crate::vibration::output::Contribution,
        force: bool,
        token: u64,
        motor_token: u64,
    ) -> crate::vibration::output::SubmitOutcome {
        self.output_arbiter.submit_audio_checked_display(
            epoch,
            value,
            force,
            /* 锁内实时检查：两套配置稳定 + 非零输出必须处于启用/自检闸门内。 */
            &|| {
                self.audio_config_stable(token)
                    && self.motor_config_stable(motor_token)
                    && (value.is_zero() || self.is_enabled() || self.self_check_active())
            },
            Some((&self.out_l, &self.out_r)),
        )
    }

    /// 音频边界 (关闭/设备错误/白名单切换/模式切换): 只失效 audio，
    /// **绝不清游戏贡献、绝不复活 stopped**。
    pub fn invalidate_audio_output(&self, status: u8) {
        self.out_l.store(0, Ordering::Relaxed);
        self.out_r.store(0, Ordering::Relaxed);
        self.status.store(status, Ordering::Relaxed);
        /* invalidate_audio 内部同锁清 audio + dispatch 新 max(game)，不碰 game。 */
        let _ = self.output_arbiter.invalidate_audio();
        if let Ok(mut t) = self.telemetry.try_lock() {
            t.level_l = 0.0;
            t.level_r = 0.0;
            t.smart_active = false;
            t.smart_duration_ms = 0.0;
        }
    }

    /// 条件音频边界（供设备错误/白名单/切源等旧批次来源）：
    /// 只有 `epoch` 仍是当前音频 epoch 且 config token 稳定时，才同锁清 audio
    /// 并 dispatch。返回新的 epoch 供调用方刷新；旧批次返回 None。
    pub fn invalidate_audio_output_checked(
        &self,
        status: u8,
        epoch: u64,
        token: u64,
    ) -> Option<u64> {
        let result = self
            .output_arbiter
            .invalidate_audio_checked(epoch, &|| self.audio_config_stable(token));
        if result.is_some() {
            self.out_l.store(0, Ordering::Relaxed);
            self.out_r.store(0, Ordering::Relaxed);
            self.status.store(status, Ordering::Relaxed);
            if let Ok(mut t) = self.telemetry.try_lock() {
                t.level_l = 0.0;
                t.level_r = 0.0;
                t.smart_active = false;
                t.smart_duration_ms = 0.0;
            }
        }
        result
    }

    /// 马达倍率配置令牌: 偶数稳定 / 奇数写入中。音频批次读取 motor_l/r 前捕获。
    pub fn motor_config_token(&self) -> u64 {
        self.motor_config_seq.load(Ordering::Acquire)
    }

    pub fn motor_config_stable(&self, token: u64) -> bool {
        token & 1 == 0 && self.motor_config_seq.load(Ordering::Acquire) == token
    }

    /// 游戏配置开始/结束的马达段窗口: 只拒绝在途音频块，不清理已有音频贡献。
    pub fn begin_motor_config_update(&self) {
        self.motor_config_seq.fetch_add(1, Ordering::AcqRel);
    }

    pub fn end_motor_config_update(&self) {
        self.motor_config_seq.fetch_add(1, Ordering::Release);
    }

    /// 音频批次一致性令牌: 偶数 = 配置稳定；奇数 = apply_config 正在写参数。
    /// 引擎在读取参数前记录它，提交前核对，避免新 epoch 配上旧/混合参数。
    pub fn audio_config_token(&self) -> u64 {
        self.audio_config_seq.load(Ordering::Acquire)
    }

    /// ★R2.21 采集输出设备 id (空 = 跟随系统默认输出设备)。
    pub fn capture_device_id(&self) -> String {
        self.capture_device_id
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    /// 令牌是否仍是同一稳定代 (偶且未变)。
    pub fn audio_config_stable(&self, token: u64) -> bool {
        token & 1 == 0 && self.audio_config_seq.load(Ordering::Acquire) == token
    }

    /// 配置 → 原子量镜像 (AppState::new 与 reload_config 共用)。
    ///
    /// 并发边界: 开始时把 `audio_config_seq` 置奇数（引擎看到即放弃本批），
    /// 全字段写完后 `invalidate_audio` 推进音频 epoch 并清掉旧音频贡献，
    /// 最后恢复偶数。游戏贡献全程不动。
    pub fn apply_config(&self, c: &crate::config::AudioHapticsConfig) {
        /* 多 writer 串行: 否则 A 的结束偶数会把 B 的“写入中奇数”覆盖成稳定。 */
        let _writer = self.audio_config_write.lock().unwrap_or_else(|e| e.into_inner());
        let rel = Ordering::Relaxed;
        self.audio_config_seq.fetch_add(1, Ordering::AcqRel);
        /* 起始边界: 立即推进 audio epoch，任何在途旧 PCM 批次作废。 */
        self.output_arbiter.invalidate_audio();
        let wl_enabled = c.whitelist_enabled || c.whitelist_filter;
        let by_process = c.whitelist_mode.eq_ignore_ascii_case("process");
        let by_macro = !c.whitelist_source.eq_ignore_ascii_case("custom");
        let mode = c.resolved_mode();
        let test = c.separation_test.enabled(mode);
        let mut reopen = self.enabled.load(rel) != c.enabled
            || self.whitelist_enabled.load(rel) != wl_enabled
            || self.whitelist_mode_process.load(rel) != by_process
            || self.whitelist_source_macro.load(rel) != by_macro
            || self.algorithm_mode.load(rel) != mode
            || self.separation_test.load(rel) != test;
        self.enabled.store(c.enabled, rel);
        self.master_gain.store(c.master_gain_pct.clamp(0, 150), rel);
        self.low_gain.store(c.low_gain_pct.clamp(0, 200), rel);
        self.high_gain.store(c.high_gain_pct.clamp(0, 200), rel);
        self.cinema_low_gain.store(c.cinema_low_gain_pct.clamp(0, 200), rel);
        self.cinema_mid_gain.store(c.cinema_mid_gain_pct.clamp(0, 200), rel);
        self.cinema_high_gain.store(c.cinema_high_gain_pct.clamp(0, 200), rel);
        self.punch_pct.store(c.punch_pct.clamp(0, 200), rel);
        self.mask_threshold.store(c.mask_threshold.clamp(0, 1200), rel);
        self.adaptive_threshold.store(c.adaptive_threshold, rel);
        self.auto_profile.store(c.auto_profile, rel);
        self.music_mask_pct.store(c.music_mask_pct.clamp(0, 100), rel);
        self.quiet_mask.store(c.quiet_mask, rel);
        self.rhythm_pct.store(c.rhythm_pct.clamp(0, 100), rel);
        self.texture_pct.store(c.texture_pct.clamp(0, 100), rel);
        self.attack_pct.store(c.attack_pct.clamp(5, 90), rel);
        self.release_pct.store(c.release_pct.clamp(2, 60), rel);
        self.dead_zone_pct.store(c.dead_zone_pct.clamp(0, 20), rel);
        self.map_max.store(c.map_max.clamp(500, 12000), rel);
        self.dual_motor.store(c.dual_motor, rel);
        self.vocal_only.store(c.vocal_only, rel);
        self.bass_high_hz.store(c.bass_high_hz.clamp(200, 1000), rel);
        self.vocal_low_hz.store(c.vocal_low_hz.clamp(300, 1500), rel);
        self.vocal_high_hz.store(c.vocal_high_hz.clamp(1500, 8000), rel);
        self.whitelist_filter.store(c.whitelist_filter, rel);
        /* ★v24.51: 遗留别名与新开关取或 —— 老 Config.toml 的 whitelist_filter=true
         * 仍能生效; 新配置一律用 whitelist_enabled。 */
        self.whitelist_enabled.store(wl_enabled, rel);
        self.whitelist_mode_process.store(by_process, rel);
        self.whitelist_source_macro.store(by_macro, rel);
        self.whitelist_include_tree.store(true, rel);
        {
            let mut list = self.whitelist_processes.lock().unwrap_or_else(|e| e.into_inner());
            if *list != c.whitelist_processes {
                list.clone_from(&c.whitelist_processes);
                reopen = true;
            }
        }
        {
            let mut id = self.capture_device_id.lock().unwrap_or_else(|e| e.into_inner());
            if *id != c.capture_device_id {
                id.clone_from(&c.capture_device_id);
                reopen = true;
            }
        }
        if reopen {
            // 连续 A→B→A 也必须换采集代，不能只比较轮询时刻的最终值。
            self.capture_seq.fetch_add(1, rel);
        }
        self.smart_enabled.store(c.smart_enabled, rel);
        self.smart_strength.store(c.smart_strength_pct.clamp(0, 100), rel);
        self.smart_duration.store(c.smart_duration_pct.clamp(0, 100), rel);
        // 直接比较解析出的键，避免滑杆每次变动都分配小写字符串。
        if let Some(raw) = c.audio_algorithm_mode.as_deref() {
            if !raw.eq_ignore_ascii_case(algorithm_mode_name(mode)) {
                static LOGGED: AtomicBool = AtomicBool::new(false);
                if !LOGGED.swap(true, Ordering::Relaxed) {
                    crate::vibration::vib_log(&format!(
                        "[AUDIO] audio_algorithm_mode=\"{raw}\" 非法 → 降级 B"
                    ));
                }
            }
        }
        if reopen || !supports_audio_calibration(mode) {
            self.calibrate_until.store(0, rel);
            self.calib_result.store(0, rel);
        }
        self.algorithm_mode.store(mode, rel);
        self.separation_test.store(test, rel);
        self.d_profile_id.store(crate::config::audio_snapshot::d_profile_code(c.d_profile_id.as_deref()), rel);
        self.d_profile_revision.store(c.d_profile_revision, rel);
        self.c_upgrade.store(c.c_upgrade_pct.clamp(0, 100), rel);
        self.c_sustain_suppress
            .store(c.c_sustain_suppress_pct.clamp(0, 100), rel);
        self.c_bgm_filter.store(c.c_bgm_filter, rel);
        /* ★R2.25 混合震动: 把开关 + DLL 接收强度推到唯一输出仲裁状态。
         * 状态只存在 arbiter 一份, 不在 audio_state 重复镜像, 避免漂移。 */
        self.output_arbiter.set_hybrid(
            // 影音播放没有战斗事件。只旁路当下的门控，保留原配置和全局增益。
            c.hybrid_enabled && mode != AUDIO_ALGO_E,
            c.dll_blend_pct,
            c.smart_output_gain_pct,
        );
        /* 结束边界: 再次同锁推进 epoch + 清 audio + dispatch；旧批次已无法进入。 */
        let _ = self.output_arbiter.invalidate_audio();
        if !c.enabled || reopen {
            // 切模式或音源后，扳机读取的音频电平也不能继续沿用上次输出。
            self.set_idle(if c.enabled { AUDIO_STATUS_WAIT_SOUND } else { AUDIO_STATUS_OFF });
        }
        self.audio_config_seq.fetch_add(1, Ordering::Release);
        drop(_writer);
        if reopen { self.wake_engine(); }
    }

    // 锁内置位：配置在 wait 前一刻变更也不丢唤醒。重复变更只需要读一次最终快照。
    pub(crate) fn wake_engine(&self) {
        let (flag, cv) = &self.idle_wake;
        *flag.lock().unwrap_or_else(|e| e.into_inner()) = true;
        cv.notify_one();
    }

    pub(crate) fn wait_for_change(&self, timeout: std::time::Duration) {
        let (flag, cv) = &self.idle_wake;
        let lock = flag.lock().unwrap_or_else(|e| e.into_inner());
        let (mut pending, _) = cv.wait_timeout_while(lock, timeout, |v| !*v)
            .unwrap_or_else(|e| e.into_inner());
        *pending = false;
    }

    /// 测试/自检注入 sink（起线程前调用）。生产不直接绕过 XInput 的测试需要显式注入。
    pub fn set_output_sink(&mut self, sink: Box<dyn crate::vibration::output::OutputSink>) {
        self.output_arbiter.set_sink(sink);
    }

    /// 当前音频输出 epoch（测试/诊断）。
    pub fn audio_output_epoch(&self) -> u64 {
        self.output_arbiter.audio_epoch()
    }

    /// 当前游戏输出 epoch（测试/诊断）。
    pub fn game_output_epoch(&self) -> u64 {
        self.output_arbiter.game_epoch()
    }

    /// 永久停止出口（测试可直接验证 stop 后拒绝非零；生产退出走同实现）。
    pub fn stop_output(&self) {
        self.output_arbiter.stop();
    }

    /// ★v24.51 马达自检: 让引擎绕过 DSP 直接写 500ms 固定满幅脉冲,
    /// 一击区分"音频→输出链通不通"。仅产品内自检控件使用, 不参与任何算法。
    pub fn request_self_check(&self) {
        let now = crate::vibration::now_ms_u64();
        self.self_check_until
            .store(now.saturating_add(500), Ordering::Relaxed);
        self.wake_engine();
    }

    /// 自检脉冲是否仍在有效期 (震动线程用它临时放行音频输出通道)。
    #[inline]
    pub fn self_check_active(&self) -> bool {
        self.self_check_until.load(Ordering::Relaxed) > crate::vibration::now_ms_u64()
    }

    /// 拒绝切模式/改配置前已在途的校准结果；与 apply_config 串行检查后写入。
    pub fn publish_calibration_result(&self, value: u32, token: u64) -> bool {
        let _writer = self.audio_config_write.lock().unwrap_or_else(|e| e.into_inner());
        if !self.audio_config_stable(token)
            || !supports_audio_calibration(self.algorithm_mode.load(Ordering::Relaxed))
        {
            return false;
        }
        self.calib_result.store(value, Ordering::Relaxed);
        true
    }

    /// ★v24.60 自动屏蔽校准: 引擎在 3 秒内只记录背景噪声峰值,
    /// 结束后给出建议门槛 (写入 calib_result, 由 GUI 取走应用)。
    pub fn request_calibration(&self) {
        let _writer = self.audio_config_write.lock().unwrap_or_else(|e| e.into_inner());
        if !supports_audio_calibration(self.algorithm_mode.load(Ordering::Relaxed)) {
            self.calibrate_until.store(0, Ordering::Relaxed);
            self.calib_result.store(0, Ordering::Relaxed);
            return;
        }
        let now = crate::vibration::now_ms_u64();
        self.calib_result.store(0, Ordering::Relaxed);
        self.calibrate_until
            .store(now.saturating_add(3000), Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AudioHapticsConfig;

    #[test]
    fn source_change_and_self_check_wake_only_once() {
        let s = AudioHapState::default();
        let mut c = AudioHapticsConfig::default();
        c.enabled = true;
        s.apply_config(&c);
        assert!(*s.idle_wake.0.lock().unwrap());
        s.wait_for_change(std::time::Duration::ZERO);
        assert!(!*s.idle_wake.0.lock().unwrap());
        c.master_gain_pct = 88;
        s.apply_config(&c);
        assert!(!*s.idle_wake.0.lock().unwrap());
        s.request_self_check();
        assert!(*s.idle_wake.0.lock().unwrap());
    }

    #[test]
    fn audio_state_defaults_are_zero_and_off() {
        let s = AudioHapState::default();
        assert!(!s.is_enabled());
        assert_eq!(s.output(), (0, 0));
        assert_eq!(s.status.load(Ordering::Relaxed), AUDIO_STATUS_OFF);
        // 引擎默认参数 = 内置预设第一档 (★R2.19 起为「清晰音效」; 断言跟随排序不写死)
        let g = &crate::audio_haptics::mapping::PRESETS[0];
        assert_eq!(s.mask_threshold.load(Ordering::Relaxed), g.mask_threshold);
        assert_eq!(
            s.adaptive_threshold.load(Ordering::Relaxed),
            g.adaptive_threshold
        );
        assert_eq!(s.auto_profile.load(Ordering::Relaxed), g.auto_profile);
        assert_eq!(s.master_gain.load(Ordering::Relaxed), g.master_gain_pct);
    }

    #[test]
    fn audio_state_apply_config_mirrors_and_clamps() {
        let s = AudioHapState::default();
        let mut c = AudioHapticsConfig::default();
        c.enabled = true;
        c.whitelist_include_tree = false; // 旧配置也绝不能反选目标游戏
        c.master_gain_pct = 300; // 超界 → 收敛到 150
        c.mask_threshold = 99999; // 超界 → 收敛到 1200
        c.whitelist_filter = true;
        s.apply_config(&c);
        assert!(s.is_enabled());
        assert_eq!(s.master_gain.load(Ordering::Relaxed), 150);
        assert_eq!(s.mask_threshold.load(Ordering::Relaxed), 1200);
        assert!(s.whitelist_filter.load(Ordering::Relaxed));
        assert!(s.whitelist_include_tree.load(Ordering::Relaxed));
        // 关闭 → 输出/状态归零
        c.enabled = false;
        s.out_l.store(1234, Ordering::Relaxed);
        s.apply_config(&c);
        assert_eq!(s.output(), (0, 0));
        assert_eq!(s.status.load(Ordering::Relaxed), AUDIO_STATUS_OFF);
    }

    #[test]
    fn audio_state_set_idle_zeroes_output() {
        let s = AudioHapState::default();
        s.out_l.store(999, Ordering::Relaxed);
        s.out_r.store(888, Ordering::Relaxed);
        s.set_idle(AUDIO_STATUS_PAUSED);
        assert_eq!(s.output(), (0, 0));
        assert_eq!(s.status.load(Ordering::Relaxed), AUDIO_STATUS_PAUSED);
    }

    #[test]
    fn audio_status_names_are_distinct() {
        let names: Vec<_> = (0..=5).map(audio_status_name).collect();
        for i in 0..names.len() {
            for j in (i + 1)..names.len() {
                assert_ne!(names[i], names[j], "状态 {} 与 {} 文案重复", i, j);
            }
        }
    }

    #[test]
    fn calibration_request_sets_window() {
        let s = AudioHapState::default();
        assert_eq!(s.calibrate_until.load(Ordering::Relaxed), 0);
        s.request_calibration();
        let until = s.calibrate_until.load(Ordering::Relaxed);
        let now = crate::vibration::now_ms_u64();
        assert!(
            until > now && until - now <= 3100,
            "校准窗口应为 3 秒: until={until} now={now}"
        );
    }

    #[test]
    fn mode_switch_clears_calibration_and_rejects_late_results() {
        let s = AudioHapState::default();
        s.request_calibration();
        let old = s.audio_config_token();
        assert!(s.publish_calibration_result(333, old));
        let mut c = AudioHapticsConfig::default();
        c.audio_algorithm_mode = Some("b".into());
        s.apply_config(&c);
        assert_eq!(s.calibrate_until.load(Ordering::Relaxed), 0);
        assert_eq!(s.calib_result.load(Ordering::Relaxed), 0);
        assert!(!s.publish_calibration_result(444, old));
        c.audio_algorithm_mode = Some("d".into());
        c.d_profile_id = Some("crisp".into());
        c.d_profile_revision = 1;
        s.apply_config(&c);
        s.request_calibration();
        assert_eq!(s.calibrate_until.load(Ordering::Relaxed), 0);
        assert!(!s.publish_calibration_result(555, s.audio_config_token()));
        assert_eq!(s.d_profile_id.load(Ordering::Relaxed), 6);
        assert_eq!(s.d_profile_revision.load(Ordering::Relaxed), 1);
        // 身份不再依赖可调参数。
        c.punch_pct = 8;
        c.attack_pct = 6;
        s.apply_config(&c);
        assert_eq!(s.d_profile_id.load(Ordering::Relaxed), 6);
    }

    #[test]
    fn cinema_temporarily_bypasses_game_gate_but_keeps_gain_and_whitelist() {
        use crate::vibration::output::{Contribution, OutputSink, SubmitOutcome};
        use std::sync::atomic::Ordering::Relaxed;
        use std::sync::Arc;

        #[derive(Default, Clone)]
        struct Monitor(Arc<Mutex<Contribution>>);
        impl OutputSink for Monitor {
            fn write(&self, frame: Contribution, _: bool) -> bool {
                *self.0.lock().unwrap() = frame;
                true
            }
        }

        let sink = Monitor::default();
        let mut state = AudioHapState::default();
        state.set_output_sink(Box::new(sink.clone()));
        let mut c = AudioHapticsConfig {
            enabled: true,
            hybrid_enabled: true,
            dll_blend_pct: 30,
            smart_output_gain_pct: 50,
            whitelist_enabled: true,
            whitelist_source: "custom".into(),
            whitelist_processes: vec!["player.exe".into()],
            ..Default::default()
        };
        let audio = Contribution { left: 30_000, right: 10_000 };
        let submit = || state.submit_audio_block(
            state.audio_output_epoch(), audio, true, state.audio_config_token(),
        );
        state.apply_config(&c);
        assert_eq!(submit(), SubmitOutcome::Suppressed);
        state.request_calibration();
        c.audio_algorithm_mode = Some("E".into());
        state.apply_config(&c);
        assert_eq!(state.algorithm_mode.load(Relaxed), AUDIO_ALGO_E);
        assert!(state.whitelist_enabled.load(Relaxed));
        assert!(!state.whitelist_source_macro.load(Relaxed));
        assert_eq!(*state.whitelist_processes.lock().unwrap(), c.whitelist_processes);
        state.request_calibration();
        assert_eq!(state.calibrate_until.load(Relaxed), 0);
        assert!(!state.publish_calibration_result(111, state.audio_config_token()));
        assert_eq!(submit(), SubmitOutcome::Sent);
        assert_eq!(*sink.0.lock().unwrap(), Contribution { left: 15_000, right: 5_000 });

        let old_epoch = state.audio_output_epoch();
        let old_token = state.audio_config_token();
        c.audio_algorithm_mode = Some("b".into());
        state.apply_config(&c);
        assert!(c.hybrid_enabled);
        assert_eq!(state.output(), (0, 0));
        assert_eq!(*sink.0.lock().unwrap(), Contribution::ZERO);
        assert_eq!(
            state.submit_audio_block(old_epoch, audio, true, old_token),
            SubmitOutcome::RejectedEpoch,
        );
        assert_eq!(submit(), SubmitOutcome::Suppressed);
    }

    #[test]
    fn tuning_invalidates_output_but_only_hard_boundaries_reopen_capture() {
        let st = AudioHapState::default();
        let mut c = AudioHapticsConfig::default();
        c.enabled = true;
        c.audio_algorithm_mode = Some("c".into());
        st.apply_config(&c);
        let revision = || st.capture_seq.load(Ordering::Relaxed);
        let start = revision();
        let old = st.audio_config_token();
        for gain in 25..125 {
            c.master_gain_pct = gain;
            st.apply_config(&c);
        }
        assert!(!st.audio_config_stable(old));
        assert_eq!(revision(), start);
        c.separation_test.set(2, true);
        st.apply_config(&c);
        c.separation_test.set(2, false);
        st.apply_config(&c);
        assert_eq!(revision(), start + 2);
        c.capture_device_id = "other".into();
        st.apply_config(&c);
        c.whitelist_processes.push("game.exe".into());
        st.apply_config(&c);
        c.audio_algorithm_mode = Some("d".into());
        st.apply_config(&c);
        assert_eq!(revision(), start + 5);
    }

    /// ★C 模式: apply_config 镜像 algorithm_mode/C 参数; 旧配置 (无 mode 字段)
    /// 由 smart_enabled 推导, 升级零变化。
    #[test]
    fn c_mode_config_mirror_and_legacy_derive() {
        let st = AudioHapState::default();
        // 旧配置形态: audio_algorithm_mode=None + smart_enabled=false → A
        let mut c = AudioHapticsConfig::default();
        assert!(c.audio_algorithm_mode.is_none(), "默认配置必须无模式字段 (升级零变化)");
        st.apply_config(&c);
        assert_eq!(st.algorithm_mode.load(Ordering::Relaxed), AUDIO_ALGO_A);
        // smart_enabled=true → B (旧行为)
        c.smart_enabled = true;
        st.apply_config(&c);
        assert_eq!(st.algorithm_mode.load(Ordering::Relaxed), AUDIO_ALGO_B);
        // 显式 C: 参数镜像 + clamp
        c.audio_algorithm_mode = Some("c".into());
        c.c_upgrade_pct = 300; // 超界 → 100
        c.c_sustain_suppress_pct = 90;
        st.apply_config(&c);
        assert_eq!(st.algorithm_mode.load(Ordering::Relaxed), AUDIO_ALGO_C);
        assert_eq!(st.c_upgrade.load(Ordering::Relaxed), 100);
        assert_eq!(st.c_sustain_suppress.load(Ordering::Relaxed), 90);
        assert!(st.c_bgm_filter.load(Ordering::Relaxed));
        // 非法字符串 → 降级 B
        c.audio_algorithm_mode = Some("bogus".into());
        st.apply_config(&c);
        assert_eq!(st.algorithm_mode.load(Ordering::Relaxed), AUDIO_ALGO_B);
    }

    /// ★v24.60 一致性兜底: config.rs 是叶子模块, 默认值硬编码 (不许引用
    /// audio_haptics)。这里保证 config 默认值与内置预设第一档「清晰音效」逐字段一致,
    /// 改预设忘了同步 config 时在这里爆。
    #[test]
    fn config_defaults_match_preset() {
        let g = &crate::audio_haptics::mapping::PRESETS[0];
        let c = AudioHapticsConfig::default();
        assert_eq!(c.preset, g.name);
        assert_eq!(c.master_gain_pct, g.master_gain_pct);
        assert_eq!(c.low_gain_pct, g.low_gain_pct);
        assert_eq!(c.high_gain_pct, g.high_gain_pct);
        assert_eq!(c.cinema_low_gain_pct, crate::config::DEFAULT_CINEMA_LOW_GAIN_PCT);
        assert_eq!(c.cinema_mid_gain_pct, crate::config::DEFAULT_CINEMA_MID_GAIN_PCT);
        assert_eq!(c.cinema_high_gain_pct, crate::config::DEFAULT_CINEMA_HIGH_GAIN_PCT);
        assert_eq!(c.punch_pct, g.punch_pct);
        assert_eq!(c.mask_threshold, g.mask_threshold);
        assert_eq!(c.adaptive_threshold, g.adaptive_threshold);
        assert_eq!(c.auto_profile, g.auto_profile);
        assert_eq!(c.music_mask_pct, g.music_mask_pct);
        assert_eq!(c.quiet_mask, g.quiet_mask);
        assert_eq!(c.rhythm_pct, g.rhythm_pct);
        assert_eq!(c.texture_pct, g.texture_pct);
        assert_eq!(c.attack_pct, g.attack_pct);
        assert_eq!(c.release_pct, g.release_pct);
        assert_eq!(c.dead_zone_pct, g.dead_zone_pct);
        assert_eq!(c.map_max, g.map_max);
        assert_eq!(c.dual_motor, g.dual_motor);
        assert_eq!(c.vocal_only, g.vocal_only);
        assert_eq!(c.bass_high_hz, g.bass_high_hz);
        assert_eq!(c.vocal_low_hz, g.vocal_low_hz);
        assert_eq!(c.vocal_high_hz, g.vocal_high_hz);
    }
}
