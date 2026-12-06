//! 独立 Xbox 配置与原版 .conf 导入；来源：XboxParams / HapticsRouter v2.5，2026-12-06。
//! 只解析字符串，不读写文件；外层原子保存到 HapticsXbox.toml，启动状态由 runtime 控制。

use crate::audio_haptics::xbox_original::XboxParams;
use serde::{Deserialize, Serialize};
use std::fmt;

pub const CONFIG_FILE_NAME: &str = "HapticsXbox.toml";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", deny_unknown_fields)]
pub enum InputSource {
    Desktop,
    /// pid == 0 时由 runtime 按 name 解析，配置层不枚举进程。
    Process { pid: u32, name: String },
}

impl Default for InputSource {
    fn default() -> Self {
        Self::Process { pid: 0, name: "DFO.exe".into() }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CoreParams {
    pub gain: f32,
    pub deadzone: f32,
    pub output_gate: i32,
    pub gamma: f32,
    pub attack_ms: f32,
    pub release_ms: f32,
    pub kick: i32,
    pub kick_ms: f32,
    pub adaptive_floor: f32,
    pub transient_focus: f32,
    pub fatigue_protect: f32,
    pub background_protect: f32,
    pub max_output: i32,
}

impl Default for CoreParams {
    fn default() -> Self {
        let p = XboxParams::default();
        Self {
            gain: p.gain, deadzone: p.deadzone, output_gate: p.output_gate,
            gamma: p.gamma, attack_ms: p.attack_ms, release_ms: p.release_ms,
            kick: p.kick, kick_ms: p.kick_ms, adaptive_floor: p.adaptive_floor,
            transient_focus: p.transient_focus, fatigue_protect: p.fatigue_protect,
            background_protect: p.background_protect, max_output: p.max_output,
        }
    }
}

impl CoreParams {
    pub fn to_xbox_params(&self) -> XboxParams {
        XboxParams {
            gain: self.gain, deadzone: self.deadzone, output_gate: self.output_gate,
            gamma: self.gamma, attack_ms: self.attack_ms, release_ms: self.release_ms,
            kick: self.kick, kick_ms: self.kick_ms, adaptive_floor: self.adaptive_floor,
            transient_focus: self.transient_focus, fatigue_protect: self.fatigue_protect,
            background_protect: self.background_protect, max_output: self.max_output,
            ..XboxParams::default()
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub source: InputSource,
    pub period_ms: u32,
    pub params: CoreParams,
    pub motor_gain: f32,
    pub vib_multiplier: f32,
    pub enable_left: bool,
    pub enable_right: bool,
    pub pads: [bool; 4],
    pub trace: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            source: InputSource::default(), period_ms: 8, params: CoreParams::default(),
            motor_gain: 1.0, vib_multiplier: 1.0, enable_left: true, enable_right: true,
            pads: [true, false, false, false], trace: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConfigError {
    Parse(String),
    Invalid(String),
    Unsupported(String),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Parse(s) => write!(f, "配置解析失败：{s}"),
            Self::Invalid(s) => write!(f, "配置值无效：{s}"),
            Self::Unsupported(s) => write!(f, "尚不支持：{s}"),
        }
    }
}
impl std::error::Error for ConfigError {}

impl Config {
    pub fn pad_mask(&self) -> u8 {
        self.pads.iter().enumerate().fold(0, |mask, (i, on)| mask | (u8::from(*on) << i))
    }

    /// 只拒绝无法处理的输入，不修剪/量化原生参数；原版的范围处理仍由 core 完成。
    pub fn validate(&self) -> Result<(), ConfigError> {
        if !(1..=2000).contains(&self.period_ms) {
            return Err(ConfigError::Invalid("period_ms 必须为 1..=2000".into()));
        }
        if let InputSource::Process { pid: 0, name } = &self.source {
            if name.trim().is_empty() {
                return Err(ConfigError::Invalid("pid 为 0 时进程名不能为空".into()));
            }
        }
        let p = &self.params;
        for (name, value) in [
            ("gain", p.gain), ("deadzone", p.deadzone), ("gamma", p.gamma),
            ("attack_ms", p.attack_ms), ("release_ms", p.release_ms),
            ("kick_ms", p.kick_ms), ("adaptive_floor", p.adaptive_floor),
            ("transient_focus", p.transient_focus), ("fatigue_protect", p.fatigue_protect),
            ("background_protect", p.background_protect),
            ("motor_gain", self.motor_gain), ("vib_multiplier", self.vib_multiplier),
        ] {
            if !value.is_finite() {
                return Err(ConfigError::Invalid(format!("{name} 必须为有限数值")));
            }
        }
        if self.motor_gain < 0.0 || self.vib_multiplier < 0.0 {
            return Err(ConfigError::Invalid("motor_gain/vib_multiplier 不能为负".into()));
        }
        Ok(())
    }

    pub fn from_toml(text: &str) -> Result<Self, ConfigError> {
        let config: Self = toml::from_str(text).map_err(|e| ConfigError::Parse(e.to_string()))?;
        config.validate()?;
        Ok(config)
    }

    pub fn to_toml(&self) -> Result<String, ConfigError> {
        self.validate()?;
        toml::to_string_pretty(self).map_err(|e| ConfigError::Parse(e.to_string()))
    }

    /// 原版 key=value 文件（可用 [xbox] 分节）。非 Xbox 设备键忽略，未知 Xbox 键拒绝。
    /// 不经过百分比控件，直接 parse::<f32>()，保留 .095 等原值。
    pub fn import_original_conf(text: &str) -> Result<Self, ConfigError> {
        let mut config = Self::default();
        let mut section = String::new();
        let mut seen = std::collections::HashSet::new();
        for (index, raw) in text.trim_start_matches('\u{feff}').lines().enumerate() {
            let line = raw.split(['#', ';']).next().unwrap_or("").trim();
            if line.is_empty() { continue; }
            if line.starts_with('[') && line.ends_with(']') {
                section = line[1..line.len() - 1].trim().to_owned();
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                return Err(ConfigError::Parse(format!("第 {} 行缺少 =", index + 1)));
            };
            let key = key.trim();
            let value = value.trim();
            let full = if !key.contains('.') && !section.is_empty() {
                format!("{section}.{key}")
            } else { key.to_owned() };
            if full == "gpack" || full.starts_with("gpack.") || full.ends_with(".gpack") {
                return Err(ConfigError::Unsupported(format!("第 {} 行：{full} 游戏包", index + 1)));
            }
            let Some(key) = full.strip_prefix("xbox.") else { continue; };
            if !seen.insert(key.to_owned()) {
                return Err(ConfigError::Parse(format!("重复的 xbox.{key}")));
            }
            macro_rules! value {
                ($ty:ty) => { value.parse::<$ty>().map_err(|_| ConfigError::Parse(format!("第 {} 行 xbox.{key}={value}", index + 1)))? };
            }
            let p = &mut config.params;
            match key {
                "gain" => p.gain = value!(f32),
                "deadzone" => p.deadzone = value!(f32),
                "output_gate" => p.output_gate = value!(i32),
                "gamma" => p.gamma = value!(f32),
                "attack_ms" => p.attack_ms = value!(f32),
                "release_ms" => p.release_ms = value!(f32),
                "kick" => p.kick = value!(i32),
                "kick_ms" => p.kick_ms = value!(f32),
                "adaptive_floor" => p.adaptive_floor = value!(f32),
                "transient_focus" => p.transient_focus = value!(f32),
                "fatigue_protect" => p.fatigue_protect = value!(f32),
                "background_protect" => p.background_protect = value!(f32),
                "max_output" => p.max_output = value!(i32),
                "period_ms" => config.period_ms = value!(u32),
                "motor_gain" => config.motor_gain = value!(f32),
                "vib_multiplier" => config.vib_multiplier = value!(f32),
                "enable_left" => config.enable_left = value!(bool),
                "enable_right" => config.enable_right = value!(bool),
                "trace" => config.trace = value!(bool),
                "input_source" => {
                    let name = value.trim_matches('"');
                    config.source = if name.eq_ignore_ascii_case("desktop") {
                        InputSource::Desktop
                    } else {
                        InputSource::Process { pid: 0, name: name.to_owned() }
                    };
                }
                "pad0" => config.pads[0] = value!(bool),
                "pad1" => config.pads[1] = value!(bool),
                "pad2" => config.pads[2] = value!(bool),
                "pad3" => config.pads[3] = value!(bool),
                // auto_calibrate=false 时接受原文件默认占位值，不实现动态平衡。
                "input_gain" => {
                    if value!(f32) != 1.0 {
                        return Err(ConfigError::Unsupported("xbox.input_gain 非默认值；动态平衡尚未实现".into()));
                    }
                }
                "balance_preset" => {
                    if value!(i32) != 1 {
                        return Err(ConfigError::Unsupported("xbox.balance_preset 非默认值；动态平衡尚未实现".into()));
                    }
                }
                "auto_calibrate" => {
                    if value!(bool) {
                        return Err(ConfigError::Unsupported("xbox.auto_calibrate=true 动态平衡".into()));
                    }
                }
                _ => return Err(ConfigError::Unsupported(format!("xbox.{key}"))),
            }
        }
        config.validate()?;
        Ok(config)
    }
}
