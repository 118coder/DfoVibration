//! 音频模式记忆与预设参数拷贝（2026-12-07，来自 config/backend 音频字段）。
//! 纯配置叶子模块：不依赖运行态、算法或内置预设表。

use super::{AudioHapticsConfig, AudioPresetConfig};
use serde::{Deserialize, Serialize};

// 唯一拷贝清单：20 通用 + 5 增强 + D 身份/版本；旧 D 指纹已在通用字段中。
macro_rules! audio_parameters {
    ($($field:ident: $ty:ty),+ $(,)?) => {
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
        #[serde(default)]
        pub struct AudioModeSnapshot {
            pub preset: String,
            $(pub $field: $ty,)+
        }

        impl Default for AudioModeSnapshot {
            fn default() -> Self { Self::capture(&AudioHapticsConfig::default()) }
        }

        impl AudioModeSnapshot {
            pub fn capture(a: &AudioHapticsConfig) -> Self {
                Self { preset: a.preset.clone(), $($field: a.$field.clone(),)+ }
            }

            pub fn restore(&self, a: &mut AudioHapticsConfig) {
                a.preset = self.preset.clone();
                $(a.$field = self.$field.clone();)+
            }
        }

        impl AudioPresetConfig {
            pub fn from_audio(a: &AudioHapticsConfig, name: &str) -> Self {
                Self { name: name.to_owned(), user_modified: true, schema_version: 1, $($field: a.$field.clone(),)+ }
            }

            pub fn apply_to(&self, a: &mut AudioHapticsConfig) {
                let enhancements = (
                    a.smart_strength_pct, a.smart_duration_pct, a.c_upgrade_pct,
                    a.c_sustain_suppress_pct, a.c_bgm_filter,
                );
                a.preset = self.name.clone();
                $(a.$field = self.$field.clone();)+
                if self.schema_version == 0 {
                    // 旧格式从未保存增强设置；serde 的补值不能变成用户的选择。
                    (a.smart_strength_pct, a.smart_duration_pct, a.c_upgrade_pct,
                        a.c_sustain_suppress_pct, a.c_bgm_filter) = enhancements;
                    a.d_profile_id = None;
                    a.d_profile_revision = 0;
                }
                // 旧自定义条目没有稳定身份；仅在 D 中按原字段迁移一次。
                a.migrate_legacy_d_profile();
            }
        }

        impl Default for AudioPresetConfig {
            fn default() -> Self { Self::from_audio(&AudioHapticsConfig::default(), "") }
        }
    }
}

audio_parameters! {
    master_gain_pct: u32,
    low_gain_pct: u32,
    high_gain_pct: u32,
    cinema_low_gain_pct: u32,
    cinema_mid_gain_pct: u32,
    cinema_high_gain_pct: u32,
    punch_pct: u32,
    mask_threshold: u32,
    adaptive_threshold: bool,
    auto_profile: bool,
    music_mask_pct: u32,
    quiet_mask: bool,
    rhythm_pct: u32,
    texture_pct: u32,
    attack_pct: u32,
    release_pct: u32,
    dead_zone_pct: u32,
    map_max: u32,
    dual_motor: bool,
    vocal_only: bool,
    bass_high_hz: u32,
    vocal_low_hz: u32,
    vocal_high_hz: u32,
    smart_strength_pct: u32,
    smart_duration_pct: u32,
    c_upgrade_pct: u32,
    c_sustain_suppress_pct: u32,
    c_bgm_filter: bool,
    d_profile_id: Option<String>,
    d_profile_revision: u8,
}

// 编号、配置键和快照槽是一份契约。由同一张表生成，防止新增模式能选中却不能保存。
macro_rules! audio_modes {
    ($($id:ident = $code:literal => $key:ident, $label:literal;)+) => {
        $(pub const $id: u8 = $code;)+

        #[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
        pub struct AudioModeSnapshots {
            $(
                #[serde(default, skip_serializing_if = "Option::is_none")]
                pub $key: Option<AudioModeSnapshot>,
            )+
        }

        impl AudioModeSnapshots {
            pub fn get(&self, mode: u8) -> Option<&AudioModeSnapshot> {
                match mode { $($id => self.$key.as_ref(),)+ _ => None }
            }

            fn set(&mut self, mode: u8, snapshot: AudioModeSnapshot) {
                match mode { $($id => self.$key = Some(snapshot),)+ _ => () }
            }
        }

        pub(crate) fn algorithm_mode_key(mode: u8) -> Option<&'static str> {
            match mode { $($id => Some(stringify!($key)),)+ _ => None }
        }

        pub fn algorithm_mode_name(mode: u8) -> &'static str {
            match mode { $($id => $label,)+ _ => "A" }
        }

        /// 兼容早期没有模式键的配置。显式非法值仍回退到 B。
        pub fn resolve_algorithm_mode(raw: Option<&str>, smart_enabled: bool) -> u8 {
            match raw {
                $(Some(s) if s.eq_ignore_ascii_case(stringify!($key)) => $id,)+
                Some(_) => AUDIO_ALGO_B,
                None if smart_enabled => AUDIO_ALGO_B,
                None => AUDIO_ALGO_A,
            }
        }
    };
}

audio_modes! {
    AUDIO_ALGO_A = 0 => a, "A"; // 经典
    AUDIO_ALGO_B = 1 => b, "B"; // 智能
    AUDIO_ALGO_C = 2 => c, "C"; // 事件
    AUDIO_ALGO_D = 3 => d, "D"; // Xbox
    AUDIO_ALGO_E = 4 => e, "E"; // 影音
}

/// 稳定运行态编码；255 保留给未知/未迁移的旧配置。
pub fn d_profile_code(id: Option<&str>) -> u8 {
    match id {
        Some("balanced") => 0, Some("impact") => 1, Some("sustain") => 2,
        Some("soft") => 3, Some("full") => 4, Some("heavy") => 5,
        Some("crisp") => 6, _ => 255,
    }
}

/// 不把实验选项存进参数宏，避免导入预设或第一次进入其它模式时跟着打开。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SeparationTest {
    b: bool,
    c: bool,
    d: bool,
}

impl SeparationTest {
    pub fn enabled(&self, mode: u8) -> bool {
        match mode {
            AUDIO_ALGO_B => self.b,
            AUDIO_ALGO_C => self.c,
            AUDIO_ALGO_D => self.d,
            _ => false,
        }
    }

    pub fn set(&mut self, mode: u8, enabled: bool) {
        match mode {
            AUDIO_ALGO_B => self.b = enabled,
            AUDIO_ALGO_C => self.c = enabled,
            AUDIO_ALGO_D => self.d = enabled,
            _ => (),
        }
    }
}

impl AudioHapticsConfig {
    /// 与旧 smart_enabled 推导契约一致；不引入 config -> state 依赖。
    pub fn resolved_mode(&self) -> u8 {
        resolve_algorithm_mode(self.audio_algorithm_mode.as_deref(), self.smart_enabled)
    }

    pub fn migrate_legacy_d_profile(&mut self) {
        if self.resolved_mode() != AUDIO_ALGO_D || self.d_profile_id.is_some() { return; }
        // 精确保持旧引擎的选择。未匹配旧指纹也是均衡，不能按名字猜。
        let id = match (self.punch_pct, self.music_mask_pct, self.attack_pct, self.release_pct, self.dual_motor) {
            (135, 65, 62, 8, true) => "impact",
            (82, 80, 38, 22, true) => "sustain",
            (70, 60, 35, 20, true) => "soft",
            (95, 50, 25, 30, false) => "full",
            (120, 70, 58, 12, true) => "heavy",
            (115, 75, 68, 6, true) => "crisp",
            _ => "balanced",
        };
        self.d_profile_id = Some(id.to_owned());
        self.d_profile_revision = 0;
    }

    /// 当前投影永远胜过槽中旧副本，包含导入/滑杆/校准/退出保存路径。
    pub fn capture_active_mode(&mut self) {
        self.migrate_legacy_d_profile();
        self.mode_snapshots.set(self.resolved_mode(), AudioModeSnapshot::capture(self));
    }

    /// 一个配置写锁内完成：捕获旧模式、精确恢复新模式、同步双字段。
    /// 首访初始化由后端提供；同模式不触碰任何字段。
    pub fn switch_mode(&mut self, mode: u8, initialize: impl FnOnce(&mut Self, u8)) -> bool {
        let Some(key) = algorithm_mode_key(mode) else { return false };
        if mode == self.resolved_mode() { return false; }
        self.capture_active_mode();
        let saved = self.mode_snapshots.get(mode).cloned();
        self.smart_enabled = mode != AUDIO_ALGO_A;
        self.audio_algorithm_mode = Some(key.to_owned());
        if let Some(snapshot) = saved {
            snapshot.restore(self);
        } else {
            initialize(self, mode);
        }
        self.capture_active_mode();
        true
    }
}
