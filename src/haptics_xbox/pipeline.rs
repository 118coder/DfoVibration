//! 独立 Xbox 纯采样流水线；来源：HapticsRouter v2.5 整数相位重采样与 XboxChannel，2026-12-06。
//! runtime 每次捕获唤醒必须读完全部包再 finish_wake；每个完整块立即回调，不能只取最后值。

use super::config::{Config, ConfigError};
use crate::audio_haptics::xbox_original::XboxChannel;
use std::collections::VecDeque;
use std::fmt;

pub const TARGET_RATE: u32 = 48_000;
pub const RING_CAPACITY: usize = 96_000;
/// 原版 SILENT 分支的 float 位型（0x37FBA882）；与没有 packet 的 idle 严格分开。
pub const SILENT_SAMPLE: f32 = f32::from_bits(0x37FBA882);

#[derive(Clone, Copy, Debug)]
pub enum CapturePacket<'a> {
    /// 完整立体声帧；runtime 负责 PCM 格式解码和单声道复制。
    Audio(&'a [[f32; 2]]),
    Silent { frames: usize },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputKind {
    Block,
    Idle,
    DisabledPads,
    DisabledMotors,
    Stop,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameOutput {
    /// 从 1 开始，对所有发送事件（包括归零）严格递增。
    pub sequence: u64,
    pub rms: [f32; 2],
    /// core 原始输出；Block 时不受 enable_left/right 影响。
    pub u8: [u8; 2],
    /// 原版 (out/255) * (motor_gain*vib_multiplier) * 65535，截断转换。
    pub u16: [u16; 2],
    /// 位 0..3 对应 XInput 用户 0..3；必须向每个置位手柄发送。
    pub pad_mask: u8,
    pub kind: OutputKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PipelineError {
    Config(ConfigError),
    InvalidSourceRate,
    NonFiniteSample,
    RestartRequired,
    Stopped,
}
impl fmt::Display for PipelineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Config(e) => e.fmt(f),
            Self::InvalidSourceRate => write!(f, "采样率必须为正整数"),
            Self::NonFiniteSample => write!(f, "PCM 含非有限数值"),
            Self::RestartRequired => write!(f, "改变音频源或 period_ms 需要先停止并重新创建流水线"),
            Self::Stopped => write!(f, "流水线已停止，请重新创建后启动"),
        }
    }
}
impl std::error::Error for PipelineError {}
impl From<ConfigError> for PipelineError {
    fn from(e: ConfigError) -> Self { Self::Config(e) }
}

pub struct Pipeline {
    config: Config,
    source_rate: u32,
    phase: u64,
    previous: Option<[f32; 2]>,
    queue: VecDeque<[f32; 2]>,
    dropped_frames: u64,
    channels: [XboxChannel; 2],
    sums: [f32; 2],
    partial: usize,
    idle_sent: bool,
    stopped: bool,
    sequence: u64,
    last_u16: [u16; 2],
}

impl Pipeline {
    pub fn new(config: Config, source_rate: u32) -> Result<Self, PipelineError> {
        config.validate()?;
        if source_rate == 0 { return Err(PipelineError::InvalidSourceRate); }
        Ok(Self {
            config, source_rate, phase: 0, previous: None,
            queue: VecDeque::with_capacity(RING_CAPACITY), dropped_frames: 0,
            channels: [XboxChannel::default(); 2], sums: [0.0; 2], partial: 0,
            idle_sent: false, stopped: false, sequence: 0,
            last_u16: [0; 2],
        })
    }

    pub fn config(&self) -> &Config { &self.config }
    pub fn queued_frames(&self) -> usize { self.queue.len() }
    pub fn dropped_frames(&self) -> u64 { self.dropped_frames }
    pub fn partial_frames(&self) -> usize { self.partial }
    pub fn core_states(&self) -> [[u8; 40]; 2] {
        [*self.channels[0].state_bytes(), *self.channels[1].state_bytes()]
    }

    /// 仅入队/重采样，不运行 core；runtime 须在 GetNextPacketSize == 0 后 finish_wake。
    /// 错误须由 runtime 显示并 stop；非有限样本整包拒绝，不隐藏成静音。
    pub fn enqueue_packet(&mut self, packet: CapturePacket<'_>) -> Result<(), PipelineError> {
        if self.stopped { return Err(PipelineError::Stopped); }
        match packet {
            CapturePacket::Audio(frames) => {
                if frames.iter().flatten().any(|v| !v.is_finite()) {
                    return Err(PipelineError::NonFiniteSample);
                }
                for &frame in frames { self.resample(frame); }
            }
            CapturePacket::Silent { frames } => {
                for _ in 0..frames { self.resample([SILENT_SAMPLE; 2]); }
            }
        }
        Ok(())
    }

    pub fn capture_wake<'a>(
        &mut self,
        packets: impl IntoIterator<Item = CapturePacket<'a>>,
        callback: impl FnMut(FrameOutput),
    ) -> Result<(), PipelineError> {
        for packet in packets { self.enqueue_packet(packet)?; }
        if self.stopped { return Err(PipelineError::Stopped); }
        self.finish_wake(callback);
        Ok(())
    }

    /// 空 wake 仅发一次 0/0，冻结 core、重采样相位和不足一块的累计；PCM 零值仍推进。
    pub fn finish_wake(&mut self, mut callback: impl FnMut(FrameOutput)) {
        if self.stopped { return; }
        if self.queue.is_empty() {
            if !self.idle_sent {
                self.emit([0.0; 2], [0; 2], [0; 2], self.config.pad_mask(), OutputKind::Idle, &mut callback);
                self.idle_sent = true;
            }
            return;
        }
        self.idle_sent = false;
        let block_size = self.config.period_ms as usize * 48;
        let rate = 1000.0 / self.config.period_ms as f32;
        let params = self.config.params.to_xbox_params();
        while let Some([left, right]) = self.queue.pop_front() {
            // 必须按原版 f32 顺序累计，不能改用 f64、FMA 或并行归约。
            self.sums[0] += left * left;
            self.sums[1] += right * right;
            self.partial += 1;
            if self.partial == block_size {
                let rms = [
                    (self.sums[0] / block_size as f32).sqrt(),
                    (self.sums[1] / block_size as f32).sqrt(),
                ];
                self.sums = [0.0; 2];
                self.partial = 0;
                let values = [self.channels[0].step(rms[0], rate, &params), self.channels[1].step(rms[1], rate, &params)];
                let motors = [
                    if self.config.enable_left { self.motor_value(values[0]) } else { 0 },
                    if self.config.enable_right { self.motor_value(values[1]) } else { 0 },
                ];
                self.emit(rms, values, motors, self.config.pad_mask(), OutputKind::Block, &mut callback);
            }
        }
    }

    /// 热更新原生参数/倍率/开关/手柄选择。音频源及块时长更改要求 runtime 重启采集。
    /// 移除手柄先对旧 mask 发零；关闭单侧马达也立即发送，另一侧维持最后发送值。
    pub fn update_config(&mut self, config: Config, mut callback: impl FnMut(FrameOutput)) -> Result<(), PipelineError> {
        config.validate()?;
        if self.stopped { return Err(PipelineError::Stopped); }
        if config.source != self.config.source || config.period_ms != self.config.period_ms {
            return Err(PipelineError::RestartRequired);
        }
        let removed = self.config.pad_mask() & !config.pad_mask();
        let disable_left = self.config.enable_left && !config.enable_left;
        let disable_right = self.config.enable_right && !config.enable_right;
        let old_motors = self.last_u16;
        self.config = config;
        if removed != 0 {
            self.emit([0.0; 2], [0; 2], [0; 2], removed, OutputKind::DisabledPads, &mut callback);
            // Removed-pad zero does not change the output still held by retained pads.
            self.last_u16 = old_motors;
        }
        if disable_left || disable_right {
            let motors = [if self.config.enable_left { old_motors[0] } else { 0 }, if self.config.enable_right { old_motors[1] } else { 0 }];
            self.emit([0.0; 2], [0; 2], motors, self.config.pad_mask(), OutputKind::DisabledMotors, &mut callback);
        }
        Ok(())
    }

    /// 发零给当前选择的手柄并丢弃采样/core；重复 stop 不重复发送，不能再喂包。
    pub fn stop(&mut self, mut callback: impl FnMut(FrameOutput)) {
        if self.stopped { return; }
        self.emit([0.0; 2], [0; 2], [0; 2], self.config.pad_mask(), OutputKind::Stop, &mut callback);
        self.queue.clear();
        self.channels = [XboxChannel::default(); 2];
        self.sums = [0.0; 2];
        self.partial = 0;
        self.phase = 0;
        self.previous = None;
        self.stopped = true;
    }

    fn motor_value(&self, value: u8) -> u16 {
        // Rust float->u16 截断；越过可表示范围时饱和，不添加增益/平滑/占空比保护。
        let gain = self.config.motor_gain.clamp(0.0, 200.0)
            * self.config.vib_multiplier.clamp(0.0, 10.0);
        (value as f32 / 255.0 * gain * 65535.0) as u16
    }

    fn emit(&mut self, rms: [f32; 2], values: [u8; 2], motors: [u16; 2], pad_mask: u8, kind: OutputKind, callback: &mut impl FnMut(FrameOutput)) {
        self.sequence += 1;
        self.last_u16 = motors;
        callback(FrameOutput { sequence: self.sequence, rms, u8: values, u16: motors, pad_mask, kind });
    }

    fn resample(&mut self, frame: [f32; 2]) {
        if self.source_rate == TARGET_RATE {
            self.enqueue_48k(frame);
        } else {
            self.phase += TARGET_RATE as u64;
            let previous = self.previous.unwrap_or(frame);
            while self.phase >= self.source_rate as u64 {
                self.phase -= self.source_rate as u64;
                let weight = 1.0 - self.phase as f32 / TARGET_RATE as f32;
                self.enqueue_48k([
                    previous[0] + (frame[0] - previous[0]) * weight,
                    previous[1] + (frame[1] - previous[1]) * weight,
                ]);
            }
            self.previous = Some(frame);
        }
    }

    fn enqueue_48k(&mut self, frame: [f32; 2]) {
        if self.queue.len() == RING_CAPACITY {
            self.queue.pop_front();
            self.dropped_frames += 1;
        }
        self.queue.push_back(frame);
    }
}
