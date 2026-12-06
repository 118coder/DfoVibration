//! 独立 Xbox 的单线程 WASAPI → pipeline → XInput 运行时（新增，2026-12-06）。
//! UI 仅显式 start 才接触设备；stop/Drop 唤醒并 join，工作线程负责归零和 COM 释放。
//! wasapi 0.27 源码依据：https://docs.rs/wasapi/0.27.0/src/wasapi/api.rs.html
//! 离线入口 decode_packet/enqueue_capture_packet/finish_capture_wake 不访问设备。
//!
//! 与原版 type3 的安全差异（刻意，不当作严格复刻）：
//! - 进程环回失败不自动回退桌面音源；仅当进程/默认设备 MixFormat 都拿不到时用明确的 48k f32 兜底格式。
//! - stop/错误/panic 只对本次配置选中的 pads 写零，不触碰未拥有的手柄。
//! - 工作线程任何退出路径都归零；原版 worker 自然退出不写零。

use super::config::{Config, InputSource};
use super::pipeline::{CapturePacket, FrameOutput, OutputKind, Pipeline};
use serde_json::{Value, json};
use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Instant;
use wasapi::{AudioCaptureClient, AudioClient, BufferFlags, Direction, SampleType, StreamMode, WaveFormat};
use windows::Win32::Foundation::{CloseHandle, ERROR_NO_MORE_FILES, HANDLE, WAIT_ABANDONED_0, WAIT_FAILED, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForMultipleObjects};
use windows::Win32::UI::Input::XboxController::{XINPUT_STATE, XINPUT_VIBRATION};

#[derive(Clone, Debug, Default)]
pub struct RuntimeStatus {
    pub running: bool,
    pub starting: bool,
    pub source: String,
    pub packets: u64,
    pub blocks: u64,
    /// 实际 XInputSetState 调用次数（包含失败及退出归零）。
    pub writes: u64,
    pub last_output: [u16; 2],
    pub error: Option<String>,
}

type Status = Arc<Mutex<RuntimeStatus>>;

fn with_status(status: &Status, f: impl FnOnce(&mut RuntimeStatus)) {
    let mut guard = status.lock().unwrap_or_else(|e| e.into_inner());
    f(&mut guard);
}

/// 仅为线程间共享的 Win32 内核事件；不承载任何 COM 对象。
struct StopSignal {
    event: HANDLE,
    requested: AtomicBool,
}
// SAFETY: event 为线程安全的内核事件；只调用 SetEvent/Wait，最后一个 Arc drop 才关闭。
unsafe impl Send for StopSignal {}
unsafe impl Sync for StopSignal {}
impl Drop for StopSignal {
    fn drop(&mut self) {
        unsafe { let _ = CloseHandle(self.event); }
    }
}

/// UI 持有；构造及闲置 Drop 均不访问音频或手柄。
#[derive(Default)]
pub struct Controller {
    status: Status,
    worker: Option<JoinHandle<Result<(), String>>>,
    stop_signal: Option<Arc<StopSignal>>,
}

impl Controller {
    pub fn new() -> Self { Self::default() }

    /// trace_path 是完整 JSONL 文件路径。trace=false 时不创建文件。
    /// 返回成功表示线程已启动；异步设备初始化结果见 snapshot。
    pub fn start(&mut self, config: Config, trace_path: PathBuf) -> Result<(), String> {
        config.validate().map_err(|e| e.to_string())?;
        if let Some(worker) = self.worker.as_ref() {
            if !worker.is_finished() { return Err("采集正在启动或运行，请先停止".into()); }
            // 先回收已结束的线程；旧错误保留在 UI，下一次显式启动允许重试。
            let _ = self.stop();
        }
        let event = unsafe { CreateEventW(None, true, false, None) }
            .map_err(|e| format!("创建停止事件失败：{e}"))?;
        let signal = Arc::new(StopSignal { event, requested: AtomicBool::new(false) });
        let status = Arc::clone(&self.status);
        with_status(&status, |s| *s = RuntimeStatus {
            starting: true, source: format!("{:?}", config.source), ..Default::default()
        });
        let worker_signal = Arc::clone(&signal);
        let worker_status = Arc::clone(&status);
        match thread::Builder::new().name("haptics-xbox-capture".into()).spawn(move || {
            worker_main(config, trace_path, worker_signal, worker_status)
        }) {
            Ok(worker) => {
                self.stop_signal = Some(signal);
                self.worker = Some(worker);
                Ok(())
            }
            Err(e) => {
                let error = format!("启动采集线程失败：{e}");
                with_status(&status, |s| { s.starting = false; s.error = Some(error.clone()); });
                Err(error)
            }
        }
    }

    pub fn snapshot(&self) -> RuntimeStatus {
        self.status.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// 即使 SetEvent 失败也 join；200ms 超时和原子标记仍可终止采集循环。
    pub fn stop(&mut self) -> Result<(), String> {
        let signal_error = self.stop_signal.as_ref().and_then(|signal| {
            signal.requested.store(true, Ordering::Release);
            unsafe { SetEvent(signal.event) }.err().map(|e| format!("唤醒停止事件失败：{e}"))
        });
        let result = self.worker.take().map(|worker| {
            worker.join().unwrap_or_else(|_| Err("采集线程异常退出".into()))
        }).unwrap_or(Ok(()));
        self.stop_signal = None;
        let result = result.and_then(|()| signal_error.map_or(Ok(()), Err));
        with_status(&self.status, |s| {
            s.running = false;
            s.starting = false;
            if let Err(error) = &result { s.error = Some(error.clone()); }
        });
        result
    }
}

impl Drop for Controller {
    fn drop(&mut self) { let _ = self.stop(); }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SampleEncoding { Float32, Float64, Unsigned8, Signed16, Signed24, Signed32 }

#[derive(Clone, Copy, Debug)]
pub struct PacketFormat {
    pub sample_rate: u32,
    pub channels: usize,
    pub block_align: usize,
    pub encoding: SampleEncoding,
}

impl PacketFormat {
    fn from_wave(format: &WaveFormat) -> Result<Self, String> {
        let encoding = match (format.get_subformat().map_err(|e| e.to_string())?, format.get_bitspersample()) {
            (SampleType::Float, 32) => SampleEncoding::Float32,
            (SampleType::Float, 64) => SampleEncoding::Float64,
            (SampleType::Int, 8) => SampleEncoding::Unsigned8,
            (SampleType::Int, 16) => SampleEncoding::Signed16,
            (SampleType::Int, 24) => SampleEncoding::Signed24,
            (SampleType::Int, 32) => SampleEncoding::Signed32,
            (kind, bits) => return Err(format!("不支持的采集格式：{kind:?}/{bits}bit")),
        };
        let result = Self {
            sample_rate: format.get_samplespersec(), channels: format.get_nchannels() as usize,
            block_align: format.get_blockalign() as usize, encoding,
        };
        result.validate()?;
        Ok(result)
    }

    fn sample_bytes(self) -> usize {
        match self.encoding {
            SampleEncoding::Float64 => 8,
            SampleEncoding::Float32 | SampleEncoding::Signed32 => 4,
            SampleEncoding::Signed24 => 3,
            SampleEncoding::Signed16 => 2,
            SampleEncoding::Unsigned8 => 1,
        }
    }

    fn validate(self) -> Result<(), String> {
        let expected = self.channels.checked_mul(self.sample_bytes());
        if self.sample_rate == 0 || self.channels == 0 || expected != Some(self.block_align) {
            return Err("采集格式的采样率、声道数或帧宽无效".into());
        }
        Ok(())
    }
}

/// 只取每帧前两声道；单声道复制到右声道，24-in-32 使用左对齐的容器归一化。
/// 不裁剪/加增益/混合环绕声道。拒绝非有限 Float 输入，避免污染核心状态。
pub fn decode_packet(bytes: &[u8], frames: usize, format: PacketFormat, output: &mut Vec<[f32; 2]>) -> Result<(), String> {
    format.validate()?;
    let required = frames.checked_mul(format.block_align).ok_or("采集包长度溢出")?;
    if bytes.len() != required { return Err(format!("采集包长度错误：{} != {required}", bytes.len())); }
    output.clear();
    output.try_reserve(frames).map_err(|e| format!("分配 PCM 缓冲失败：{e}"))?;
    let width = format.sample_bytes();
    let sample = |data: &[u8]| -> f32 {
        match format.encoding {
            SampleEncoding::Float32 => f32::from_le_bytes(data[..4].try_into().unwrap()),
            SampleEncoding::Float64 => f64::from_le_bytes(data[..8].try_into().unwrap()) as f32,
            SampleEncoding::Unsigned8 => (data[0] as f32 - 128.0) / 128.0,
            SampleEncoding::Signed16 => i16::from_le_bytes(data[..2].try_into().unwrap()) as f32 / 32768.0,
            SampleEncoding::Signed24 => {
                let value = ((data[0] as i32) | ((data[1] as i32) << 8) | ((data[2] as i32) << 16)) << 8 >> 8;
                value as f32 / 8_388_608.0
            }
            SampleEncoding::Signed32 => i32::from_le_bytes(data[..4].try_into().unwrap()) as f32 / 2_147_483_648.0,
        }
    };
    for frame in bytes.chunks_exact(format.block_align) {
        let left = sample(frame);
        let right = if format.channels == 1 { left } else { sample(&frame[width..]) };
        if !left.is_finite() || !right.is_finite() { output.clear(); return Err("采集包包含非有限 PCM 样本".into()); }
        output.push([left, right]);
    }
    Ok(())
}

/// 真实采集与离线重放共用的包入口。SILENT 只传标记与帧数，由 pipeline 决定样本。
pub fn enqueue_capture_packet(pipeline: &mut Pipeline, bytes: &[u8], frames: usize, format: PacketFormat,
    flags: BufferFlags, scratch: &mut Vec<[f32; 2]>) -> Result<(), String> {
    format.validate()?;
    if flags.silent {
        pipeline.enqueue_packet(CapturePacket::Silent { frames }).map_err(|e| e.to_string())
    } else {
        decode_packet(bytes, frames, format, scratch)?;
        pipeline.enqueue_packet(CapturePacket::Audio(scratch)).map_err(|e| e.to_string())
    }
}

/// 离线测试可实现记录 sink；运行时实现逐 output 直接写 XInput，不存在发送线程。
pub trait OutputSink { fn output(&mut self, frame: FrameOutput); }

pub fn finish_capture_wake(pipeline: &mut Pipeline, sink: &mut impl OutputSink) {
    pipeline.finish_wake(|frame| sink.output(frame));
}

struct ComApartment;
impl ComApartment {
    fn new() -> Result<Self, String> {
        wasapi::initialize_mta().ok().map_err(|e| format!("初始化 COM MTA 失败：{e}"))?;
        Ok(Self)
    }
}
impl Drop for ComApartment { fn drop(&mut self) { wasapi::deinitialize(); } }

fn default_render_client() -> Result<AudioClient, String> {
    let enumerator = wasapi::DeviceEnumerator::new().map_err(|e| format!("音频设备枚举：{e}"))?;
    let device = enumerator
        .get_default_device(Direction::Render)
        .map_err(|e| format!("默认播放设备：{e}"))?;
    device
        .get_iaudioclient()
        .map_err(|e| format!("默认播放设备音频客户端：{e}"))
}

fn default_render_mixformat() -> Result<WaveFormat, String> {
    default_render_client()?
        .get_mixformat()
        .map_err(|e| format!("默认播放设备混音格式：{e}"))
}

struct CaptureSession {
    // 按声明顺序释放：capture → audio → event。COM apartment 在整个会话外层保活。
    capture: AudioCaptureClient,
    audio: AudioClient,
    event: wasapi::Handle,
    format: PacketFormat,
    started: bool,
}

impl CaptureSession {
    fn open(source: &InputSource) -> Result<(Self, String), String> {
        // 原版 05C700 的 Initialize flags=0x60000 只含 LOOPBACK|EVENTCALLBACK，不请求
        // AUTOCONVERTPCM；buffer_duration 为 10*10000=100000 (100ns)，即 10ms。
        // 非 48k 输入由 Pipeline 的整数相位重采样处理。
        let (mut audio, wave, source_name) = match source {
            InputSource::Desktop => {
                let audio = default_render_client()?;
                let wave = audio.get_mixformat().map_err(|e| format!("桌面混音格式：{e}"))?;
                (audio, wave, "桌面全部音频".into())
            }
            InputSource::Process { pid, name } => {
                let target = if *pid == 0 { resolve_process_name(name)? } else { *pid };
                // true = INCLUDE_TARGET_PROCESS_TREE；false 在 0.27 实际表示 EXCLUDE_TREE。
                let audio = AudioClient::new_application_loopback_client(target, true)
                    .map_err(|e| format!("进程环回 PID={target}：{e}（不自动回退桌面音源）"))?;
                // 原版进程路径优先取进程 MixFormat；失败时复制默认 render 设备的 MixFormat。
                // 两者都失败才使用明确的 48k f32 立体声兜底格式，仍不切换音源。
                let (wave, note) = match audio.get_mixformat() {
                    Ok(wave) => (wave, String::new()),
                    Err(process_error) => match default_render_mixformat() {
                        Ok(wave) => (
                            wave,
                            format!("（进程 MixFormat 失败：{process_error}；使用默认播放设备 MixFormat）"),
                        ),
                        Err(default_error) => (
                            WaveFormat::new(32, 32, SampleType::Float, 48_000, 2, None),
                            format!("（进程/默认设备 MixFormat 均失败：{process_error}；{default_error}；使用 48k f32 立体声兜底格式）"),
                        ),
                    },
                };
                (audio, wave, format!("进程 {name} / PID {target}（含子进程）{note}"))
            }
        };
        let format = PacketFormat::from_wave(&wave)?;
        audio.initialize_client(&wave, Direction::Capture, StreamMode::EventsShared {
            autoconvert: false, buffer_duration_hns: 100_000,
        }, None).map_err(|e| format!("初始化事件环回失败：{e}"))?;
        let event = audio.set_get_eventhandle().map_err(|e| format!("创建采集事件失败：{e}"))?;
        let capture = audio.get_audiocaptureclient().map_err(|e| format!("获取采集客户端失败：{e}"))?;
        Ok((Self { capture, audio, event, format, started: false }, source_name))
    }

    fn start(&mut self) -> Result<(), String> {
        self.audio.start_stream().map_err(|e| format!("启动音频流失败：{e}"))?;
        self.started = true;
        Ok(())
    }

    fn stop(&mut self) -> Result<(), String> {
        if self.started {
            self.audio.stop_stream().map_err(|e| format!("停止音频流失败：{e}"))?;
            self.started = false;
        }
        Ok(())
    }
}
impl Drop for CaptureSession { fn drop(&mut self) { let _ = self.stop(); } }

/// 精确、不区分 ASCII 大小写的 exe 名匹配；多个实例必须由用户填 PID。
pub fn resolve_process_name(name: &str) -> Result<u32, String> {
    let name = name.trim();
    if name.is_empty() || name.contains(['/', '\\']) { return Err("请输入进程文件名，例如 DFO.exe，或填写 PID".into()); }
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }.map_err(|e| format!("枚举进程失败：{e}"))?;
    struct Snapshot(HANDLE);
    impl Drop for Snapshot { fn drop(&mut self) { unsafe { let _ = CloseHandle(self.0); } } }
    let snapshot = Snapshot(snapshot);
    let mut entry = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
    let mut result = unsafe { Process32FirstW(snapshot.0, &mut entry) };
    let mut matches = Vec::new();
    loop {
        if let Err(error) = result {
            if error.code() == windows::core::HRESULT::from_win32(ERROR_NO_MORE_FILES.0) { break; }
            return Err(format!("读取进程列表失败：{error}"));
        }
        let end = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(entry.szExeFile.len());
        if String::from_utf16_lossy(&entry.szExeFile[..end]).eq_ignore_ascii_case(name) {
            matches.push(entry.th32ProcessID);
        }
        result = unsafe { Process32NextW(snapshot.0, &mut entry) };
    }
    match matches.as_slice() {
        [pid] => Ok(*pid),
        [] => Err(format!("未找到进程 {name}；请先启动目标程序或填写 PID")),
        _ => Err(format!("发现多个 {name} 实例 {matches:?}，请填写明确的 PID")),
    }
}

struct Trace {
    writer: Option<BufWriter<File>>,
    origin: Instant,
    sequence: u64,
    failure: Option<String>,
}
impl Trace {
    fn open(enabled: bool, path: PathBuf) -> Result<Self, String> {
        let writer = if enabled {
            Some(BufWriter::new(OpenOptions::new().write(true).create_new(true).open(&path)
                .map_err(|e| format!("创建 trace {} 失败：{e}", path.display()))?))
        } else { None };
        Ok(Self { writer, origin: Instant::now(), sequence: 0, failure: None })
    }
    fn enabled(&self) -> bool { self.writer.is_some() }
    fn event(&mut self, kind: &str, data: Value) {
        let Some(writer) = self.writer.as_mut() else { return; };
        if self.failure.is_some() { return; }
        self.sequence += 1;
        let value = json!({"event":kind,"sequence":self.sequence,"instant_us":self.origin.elapsed().as_micros() as u64,"data":data});
        let result = serde_json::to_writer(&mut *writer, &value).map_err(|e| e.to_string())
            .and_then(|()| writer.write_all(b"\n").map_err(|e| e.to_string()));
        if let Err(error) = result { self.failure = Some(format!("写 trace 失败：{error}")); }
    }
    fn flush(&mut self) -> Result<(), String> {
        if let Some(writer) = self.writer.as_mut() {
            if let Err(error) = writer.flush() { self.failure = Some(format!("刷新 trace 失败：{error}")); }
        }
        self.failure.clone().map_or(Ok(()), Err)
    }
}

struct XInputSink {
    status: Status,
    stop: Arc<StopSignal>,
    trace: Trace,
    selected_mask: u8,
    active: bool,
    zeroed: bool,
    write_sequence: u64,
    output_sequence: u64,
    packet_sequence: u64,
    wake_sequence: u64,
}
impl XInputSink {
    fn report_error(&mut self, error: String) {
        if self.trace.enabled() {
            self.trace.event("error", json!({"message":error}));
        }
        with_status(&self.status, |s| s.error = Some(error));
    }
    /// 返回是否成功（XInputSetState 返回 ERROR_SUCCESS=0）。
    fn write(&mut self, pad: u32, motors: [u16; 2], frame_sequence: Option<u64>, reason: &str) -> bool {
        self.write_sequence += 1;
        let tracing = self.trace.enabled();
        let before = tracing.then(|| self.trace.origin.elapsed().as_micros() as u64);
        let result = unsafe { crate::xinput::xinput_set_state(pad, &XINPUT_VIBRATION {
            wLeftMotorSpeed: motors[0], wRightMotorSpeed: motors[1],
        }) };
        if let Some(before) = before {
            let after = self.trace.origin.elapsed().as_micros() as u64;
            self.trace.event("xinput_write", json!({"write_sequence":self.write_sequence,"frame_sequence":frame_sequence,
                "wake_sequence":self.wake_sequence,"pad":pad,"motors":motors,"reason":reason,
                "before_us":before,"after_us":after,"result":result}));
        }
        with_status(&self.status, |s| s.writes = self.write_sequence);
        if result != 0 {
            self.report_error(format!("XInput 写入手柄 {} 失败，错误码 {result}", pad + 1));
            false
        } else { true }
    }
    fn zero(&mut self) {
        if !self.active || self.zeroed { return; }
        let mut all_ok = true;
        for pad in 0..4 {
            if self.selected_mask & (1 << pad) != 0 {
                all_ok &= self.write(pad, [0, 0], None, "shutdown");
            }
        }
        if all_ok { self.zeroed = true; }
        with_status(&self.status, |s| s.last_output = [0, 0]);
    }
}
impl OutputSink for XInputSink {
    fn output(&mut self, frame: FrameOutput) {
        self.output_sequence += 1;
        let kind = match frame.kind {
            OutputKind::Block => "block", OutputKind::Idle => "idle",
            OutputKind::DisabledPads => "disabled_pads", OutputKind::DisabledMotors => "disabled_motors",
            OutputKind::Stop => "stop",
        };
        if self.trace.enabled() {
            self.trace.event("pipeline_output", json!({"output_sequence":self.output_sequence,"frame_sequence":frame.sequence,
                "packet_sequence":self.packet_sequence,"wake_sequence":self.wake_sequence,"kind":kind,
                "rms":frame.rms,"u8":frame.u8,"u16":frame.u16,"pad_mask":frame.pad_mask}));
        }
        with_status(&self.status, |s| { if matches!(frame.kind, OutputKind::Block) { s.blocks += 1; } });
        // Stop 请求可在计算期间到达；其后禁止非零设备写入，最终 Stop/归零仍会执行。
        if self.stop.requested.load(Ordering::Acquire) && frame.u16 != [0, 0] { return; }
        let mut all_ok = true;
        for pad in 0..4 {
            if frame.pad_mask & (1 << pad) != 0 {
                all_ok &= self.write(pad, frame.u16, Some(frame.sequence), kind);
            }
        }
        // Pipeline::stop 已对当前选择的手柄写 (0,0)；标记后 worker 收尾不再重复一帧。
        if frame.kind == OutputKind::Stop && all_ok { self.zeroed = true; }
        with_status(&self.status, |s| s.last_output = frame.u16);
    }
}
impl Drop for XInputSink {
    fn drop(&mut self) { self.zero(); let _ = self.trace.flush(); }
}

fn worker_main(config: Config, trace_path: PathBuf, signal: Arc<StopSignal>, status: Status) -> Result<(), String> {
    let trace = match Trace::open(config.trace, trace_path) {
        Ok(trace) => trace,
        Err(error) => {
            with_status(&status, |s| { s.starting = false; s.error = Some(error.clone()); });
            return Err(error);
        }
    };
    let mut sink = XInputSink {
        status: Arc::clone(&status), stop: Arc::clone(&signal), trace,
        selected_mask: config.pad_mask(), active: false, zeroed: false,
        write_sequence: 0, output_sequence: 0, packet_sequence: 0, wake_sequence: 0,
    };
    sink.trace.event("start", json!({"config":config}));
    // sink 在 catch_unwind 外持有，pipeline/采集任一路径 panic 后仍由同一 worker 归零。
    let mut result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        capture_loop(config, &signal, &status, &mut sink)
    })).unwrap_or_else(|panic| {
        let message = panic.downcast_ref::<String>().cloned()
            .or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).to_owned())).unwrap_or_else(|| "未知 panic".into());
        Err(format!("采集线程异常：{message}"))
    });
    if let Err(error) = &result { sink.report_error(error.clone()); }
    sink.zero();
    sink.trace.event("stopped", json!({"ok":result.is_ok()}));
    if let Err(error) = sink.trace.flush() {
        sink.report_error(error.clone());
        if result.is_ok() { result = Err(error); }
    }
    with_status(&status, |s| { s.running = false; s.starting = false; });
    result
}

fn capture_loop(config: Config, signal: &StopSignal, status: &Status, sink: &mut XInputSink) -> Result<(), String> {
    if signal.requested.load(Ordering::Acquire) { return Ok(()); }
    let _com = ComApartment::new()?;
    let (mut session, source) = CaptureSession::open(&config.source)?;
    let mut pipeline = Pipeline::new(config, session.format.sample_rate).map_err(|e| e.to_string())?;
    if signal.requested.load(Ordering::Acquire) { return Ok(()); }
    sink.trace.event("capture_format", json!({"source":source,"sample_rate":session.format.sample_rate,
        "channels":session.format.channels,"block_align":session.format.block_align,"encoding":format!("{:?}",session.format.encoding)}));
    session.start()?;
    sink.active = true;
    // 仅用户启动之后探测选中的槽位；不启动已有 XInputHandler 或 AppState。
    for pad in 0..4 {
        if sink.selected_mask & (1 << pad) == 0 { continue; }
        let mut state = XINPUT_STATE::default();
        let result = unsafe { crate::xinput::xinput_get_state(pad, &mut state) };
        sink.trace.event("xinput_probe", json!({"pad":pad,"result":result}));
    }
    with_status(status, |s| { s.starting = false; s.running = true; s.source = source; });
    let handles = [signal.event, session.event.as_handle()];
    let mut bytes = Vec::new();
    let mut pcm = Vec::new();
    let result = (|| -> Result<(), String> {
        while !signal.requested.load(Ordering::Acquire) {
            let wait = unsafe { WaitForMultipleObjects(&handles, false, 200) };
            // 原版把 0(WAIT_OBJECT_0) 和 0x80(WAIT_ABANDONED_0) 都当作退出；
            // 事件句柄正常不会 abandoned，这里按原合同保留。
            if wait == WAIT_OBJECT_0 || wait == WAIT_ABANDONED_0 || signal.requested.load(Ordering::Acquire) { break; }
            if wait == WAIT_FAILED { return Err(format!("等待采集事件失败：{}", windows::core::Error::from_thread())); }
            if wait.0 != WAIT_OBJECT_0.0 + 1 && wait != WAIT_TIMEOUT { return Err(format!("意外等待结果：{}", wait.0)); }
            sink.wake_sequence += 1;
            if sink.trace.enabled() {
                sink.trace.event("wake", json!({"wake_sequence":sink.wake_sequence,"timeout":wait == WAIT_TIMEOUT}));
            }
            loop {
                if signal.requested.load(Ordering::Acquire) { break; }
                let frames = session.capture.get_next_packet_size().map_err(|e| format!("读取下一包大小失败：{e}"))?
                    .ok_or("共享采集意外返回独占模式包大小")?;
                if frames == 0 { break; }
                let length = (frames as usize).checked_mul(session.format.block_align).ok_or("采集缓冲长度溢出")?;
                if length > bytes.len() { bytes.try_reserve(length - bytes.len()).map_err(|e| format!("分配采集缓冲失败：{e}"))?; }
                bytes.resize(length, 0);
                let (received, info) = session.capture.read_from_device(&mut bytes).map_err(|e| format!("读取采集包失败：{e}"))?;
                if received == 0 { break; }
                sink.packet_sequence += 1;
                if sink.trace.enabled() {
                    sink.trace.event("capture_packet", json!({"packet_sequence":sink.packet_sequence,"wake_sequence":sink.wake_sequence,
                        "frames":received,"flags":info.flags.to_u32(),"silent":info.flags.silent,
                        "data_discontinuity":info.flags.data_discontinuity,"timestamp_error":info.flags.timestamp_error,
                        "device_frame_index":info.index,"device_timestamp_100ns":info.timestamp}));
                }
                with_status(status, |s| s.packets = sink.packet_sequence);
                let length = (received as usize).checked_mul(session.format.block_align).ok_or("返回包长度溢出")?;
                let packet = bytes.get(..length).ok_or("返回包大于采集缓冲")?;
                enqueue_capture_packet(&mut pipeline, packet, received as usize, session.format, info.flags, &mut pcm)?;
            }
            if signal.requested.load(Ordering::Acquire) { break; }
            // 同一 wake 先 drain 完全部包，再逐计算块同步写入，不丢中间输出。
            finish_capture_wake(&mut pipeline, sink);
            sink.trace.flush()?;
        }
        Ok(())
    })();
    pipeline.stop(|frame| sink.output(frame));
    let stop_result = session.stop();
    if let Err(error) = &stop_result { sink.report_error(error.clone()); }
    result.and(stop_result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decoder_selects_first_two_channels_and_keeps_negative_pcm() {
        let bytes: Vec<u8> = [16384i16, -16384, 32767, -32768, 0, 1].into_iter().flat_map(i16::to_le_bytes).collect();
        let mut out = Vec::new();
        decode_packet(&bytes, 2, PacketFormat { sample_rate: 48_000, channels: 3, block_align: 6, encoding: SampleEncoding::Signed16 }, &mut out).unwrap();
        assert_eq!(out, [[0.5, -0.5], [-1.0, 0.0]]);
    }

    #[test]
    fn decoder_sign_extends_packed24_and_duplicates_mono() {
        let mut out = Vec::new();
        decode_packet(&[0, 0, 0x80, 0, 0, 0x40], 2, PacketFormat { sample_rate: 44_100, channels: 1, block_align: 3, encoding: SampleEncoding::Signed24 }, &mut out).unwrap();
        assert_eq!(out, [[-1.0, -1.0], [0.5, 0.5]]);
    }

    #[test]
    fn decoder_rejects_bad_length_and_nonfinite_input() {
        let format = PacketFormat { sample_rate: 48_000, channels: 1, block_align: 4, encoding: SampleEncoding::Float32 };
        let mut out = Vec::new();
        assert!(decode_packet(&[0; 3], 1, format, &mut out).is_err());
        assert!(decode_packet(&f32::NAN.to_le_bytes(), 1, format, &mut out).is_err());
    }
}
