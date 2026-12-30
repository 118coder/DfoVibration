//! ★v24.60 音频震动 — 参数快照 + 响应曲线 + 预设 (纯函数, 全部可单测)。
//!
//! ★v24.60 算法换代: 删除 YAMNet/MRX AI 层后, 引擎改为"频带电平跟随"路线 ——
//! 骨架 (噪声底自适应阈值 + 内容三分类 + 攻击/释放/死区) 取自
//! xbox-audio-rumble-studio (作者已书面授权), 映射手感 (频带硬门槛 + 幂律压缩 +
//! 高低频敏感度) 取自 audio-to-controller-vibration (MIT)。两份算法都没抄代码,
//! 常数按同一量纲 (int16 尺度 RMS, 见 dsp::XSCALE) 平移调优。
//!
//! ## 量纲约定 (重要)
//! xbox6.py 在 int16 原始幅度上标定 (threshold 260~600, map_in_max 4200~6000);
//! 我们的采集链是归一化 f32 (-1..1)。引擎内部统一乘 XSCALE=32768 还原到 int16
//! 尺度, 因此 xbox6 的已调参数可以 1:1 平移, 不做任何换算。
//!
//! ★2026-12-06: D 模式改回**独立 XBOX 音频算法**（参考计算核心的 XBOX 音频路线，
//! `xbox_original`）。本文件的 `XBOX_PRESETS` 只服务该路线：首档「Xbox 均衡」
//! = 原版核心默认参数，其余档为 Xbox 参数变体；D 不再走 B 的频带跟随 /
//! multiband 增强层。A/B/C 的参数与预设表完全不受影响。

use crate::state::AudioHapState;

/// 引擎参数快照 (引擎线程每 tick 从 AudioHapState 原子量搬运一次)。
#[derive(Debug, Clone)]
pub struct EngineParams {
    /// 全局总强度 % (0..=150)。即 xbox6 的 `intensity`。
    pub master: u32,
    /// 低频量感 % (0..=200) —— 左马达 (低频带) 的出力倍率。
    pub low: u32,
    /// 高频量感 % (0..=200) —— 右马达 (高频带) 的出力倍率。
    pub high: u32,
    /// E 影音模式低频/中频/高频轨增益，独立于左右马达倍率。
    pub cinema_low_gain: u32,
    pub cinema_mid_gain: u32,
    pub cinema_high_gain: u32,
    /// ★打击对比度 0..=200 (幂律 gamma, [`punch_gamma`])。
    pub punch_pct: u32,
    /// 屏蔽门槛 (int16 尺度 RMS; 比这更小的声音不震)。
    pub mask_threshold: u32,
    /// 自适应底噪: 门槛随背景噪声自动抬高 (threshold = max(固定值, 噪声底×1.55))。
    pub adaptive_threshold: bool,
    /// 智能识别: 自动判断 音乐/人声/安静 段并调整手感 (xbox6 auto_profile)。
    pub auto_profile: bool,
    /// BGM 段压制 % (0..=100): 识别为音乐时, 连续震动额外压制的比例。
    pub music_mask_pct: u32,
    /// 安静段静音: 判定为安静时输出归零 (false = 保留轻量跟随)。
    pub quiet_mask: bool,
    /// 节奏力度 % (0..=100): BGM 段跟着鼓点震的强度 (xbox6 rhythm_punch)。
    pub rhythm_pct: u32,
    /// 细腻麻感 % (0..=100): 人声细节段的微颤纹理 (xbox6 texture_amount)。
    pub texture_pct: u32,
    /// 响应速度 5..=90 (xbox6 attack_rate ×100; 越大越跟手)。
    pub attack_pct: u32,
    /// 余韵 2..=60 (xbox6 release_rate ×100; 越大拖尾越长)。
    pub release_pct: u32,
    /// 死区 0..=20 (xbox6 dead_zone ×100; 低于此值的输出归零)。
    pub dead_zone_pct: u32,
    /// 满量程 (int16 尺度 RMS; 到这个响度算满格, xbox6 map_in_max)。
    pub map_max: u32,
    /// 双马达分频: 低频带→左马达, 高频带→右马达 (AudioVibration 路线)。
    /// false = 双马达同步 (xbox6 非 dual 模式)。
    pub dual_motor: bool,
    /// 只跟人声频段 (双马达关闭时生效; xbox6 vocal_only_mode)。
    pub vocal_only: bool,
    /// 低频带上限 Hz (20..bass_high 算"低频", xbox6 bass_high)。
    pub bass_high_hz: u32,
    /// 人声频段下限 Hz (xbox6 vocal_low)。
    pub vocal_low_hz: u32,
    /// 人声频段上限 Hz (xbox6 vocal_high)。
    pub vocal_high_hz: u32,
    /// 自动屏蔽校准截止时刻 (now_ms 口径; 0 = 不在校准中)。
    pub calibrate_until_ms: u64,
    /// ★AI 智能增强: false=A 经典 (旁路), true=B AI 智能。
    pub smart_enabled: bool,
    /// 智能增强强度 % (0..=100, 0 = 等同 A 模式)。
    pub smart_strength: u32,
    /// 智能增强对持续时间/收尾的影响 % (0..=100)。
    pub smart_duration: u32,
    /// 音频算法模式 (state::audio_state::AUDIO_ALGO_A 至 AUDIO_ALGO_E)。
    pub algorithm_mode: u8,
    /// D 稳定档位身份（0..6；255兼容旧配置），独立于显示名和可调倍率。
    pub d_profile_id: u8,
    /// 0保留旧调校；1使用校准后的内置档。
    pub d_profile_revision: u8,
    /// ★C 模式 事件层增强 % (0..=100; 0 = 整层旁路 = 无损回 B)。
    pub c_upgrade: u32,
    /// ★C 模式 BGM 持续层抑制 % (0..=100; MUSIC_LOCK 时生效)。
    pub c_sustain_suppress: u32,
    /// ★C 模式 BGM 筛选开关 (false = 只做事件增强)。
    pub c_bgm_filter: bool,
}

impl EngineParams {
    pub fn load(ah: &AudioHapState) -> Self {
        use std::sync::atomic::Ordering::Relaxed;
        Self {
            master: ah.master_gain.load(Relaxed),
            low: ah.low_gain.load(Relaxed),
            high: ah.high_gain.load(Relaxed),
            cinema_low_gain: ah.cinema_low_gain.load(Relaxed),
            cinema_mid_gain: ah.cinema_mid_gain.load(Relaxed),
            cinema_high_gain: ah.cinema_high_gain.load(Relaxed),
            punch_pct: ah.punch_pct.load(Relaxed),
            mask_threshold: ah.mask_threshold.load(Relaxed),
            adaptive_threshold: ah.adaptive_threshold.load(Relaxed),
            auto_profile: ah.auto_profile.load(Relaxed),
            music_mask_pct: ah.music_mask_pct.load(Relaxed),
            quiet_mask: ah.quiet_mask.load(Relaxed),
            rhythm_pct: ah.rhythm_pct.load(Relaxed),
            texture_pct: ah.texture_pct.load(Relaxed),
            attack_pct: ah.attack_pct.load(Relaxed),
            release_pct: ah.release_pct.load(Relaxed),
            dead_zone_pct: ah.dead_zone_pct.load(Relaxed),
            map_max: ah.map_max.load(Relaxed),
            dual_motor: ah.dual_motor.load(Relaxed),
            vocal_only: ah.vocal_only.load(Relaxed),
            bass_high_hz: ah.bass_high_hz.load(Relaxed),
            vocal_low_hz: ah.vocal_low_hz.load(Relaxed),
            vocal_high_hz: ah.vocal_high_hz.load(Relaxed),
            calibrate_until_ms: ah.calibrate_until.load(Relaxed),
            smart_enabled: ah.smart_enabled.load(Relaxed),
            smart_strength: ah.smart_strength.load(Relaxed),
            smart_duration: ah.smart_duration.load(Relaxed),
            algorithm_mode: ah.algorithm_mode.load(Relaxed),
            d_profile_id: ah.d_profile_id.load(Relaxed),
            d_profile_revision: ah.d_profile_revision.load(Relaxed),
            c_upgrade: ah.c_upgrade.load(Relaxed),
            c_sustain_suppress: ah.c_sustain_suppress.load(Relaxed),
            c_bgm_filter: ah.c_bgm_filter.load(Relaxed),
        }
    }
}

/// ★打击对比度 → 幂律指数 gamma (v24.59 引入, v24.60 语义不变)。
///
/// 曲线形式 `((rms-门槛)/(满量程-门槛))^gamma` (xbox6 `map_value_gamma`):
/// gamma<1 压缩 → 轻声也有明显反馈 ("招招有震动"); gamma>1 扩张 → 只有重击才震。
///
/// | punch_pct | gamma | 体感 |
/// |---|---|---|
/// | 0   | 0.45 | 强压缩: 几乎所有过门槛的声音都顶到高输出 |
/// | 82  | 0.90 | 默认 (用户实机调校值): 轻微压缩, 招招有震 |
/// | 100 | 1.00 | 线性 |
/// | 146 | 1.55 | 强扩张: 只有真正的重击才明显 |
pub fn punch_gamma(pct: u32) -> f32 {
    let p = pct.min(200) as f32 / 100.0;
    if p <= 1.0 {
        0.45 + p * 0.55
    } else {
        1.0 + (p - 1.0) * 1.2
    }
}

/// xbox6 的响应映射 (逐字平移): 门槛以下归零, 门槛→满量程 线性归一后取幂。
pub fn map_value_gamma(value: f32, threshold: f32, in_max: f32, gamma: f32) -> f32 {
    if value <= threshold {
        return 0.0;
    }
    let span = (in_max - threshold).max(1.0);
    let normalized = ((value - threshold) / span).clamp(0.0, 1.0);
    normalized.powf(gamma.max(0.1))
}

/// xbox6 的攻/放平滑 (逐字平移): 上升用 attack、下降用 release (0..1 的速率)。
pub fn smooth_signal(current: f32, target: f32, attack: f32, release: f32) -> f32 {
    let rate = if target > current { attack } else { release };
    current + (target - current) * rate.clamp(0.0, 1.0)
}

/// 内容分类的模式编号 (GUI/遥测/日志共用)。
pub const MODE_NORMAL: u8 = 0; // 游戏/普通声音
pub const MODE_MUSIC: u8 = 1; // BGM
pub const MODE_VOCAL: u8 = 2; // 人声/细节 (ASMR)
pub const MODE_QUIET: u8 = 3; // 安静

/// 内容三分类 (xbox6 `classify_content` 逐字平移, 量纲 int16 尺度)。
/// 返回 [`MODE_NORMAL`] / [`MODE_MUSIC`] / [`MODE_VOCAL`] / [`MODE_QUIET`]。
pub fn classify_content(
    total_rms: f32,
    vocal_rms: f32,
    bass_rms: f32,
    transient_avg: f32,
    previous_mode: u8,
) -> u8 {
    if total_rms < 55.0 {
        return MODE_QUIET;
    }
    let total = total_rms.max(1.0);
    let bass_ratio = bass_rms / total;
    let vocal_ratio = vocal_rms / total;
    let transient = transient_avg.clamp(0.0, 1.0);

    let music_score = bass_ratio * 1.25 + transient * 1.65;
    let asmr_score = vocal_ratio * 1.15
        + (1.0 - (transient * 2.4).min(1.0)) * 0.55
        - bass_ratio * 0.45;

    let (music_score, asmr_score) = match previous_mode {
        MODE_MUSIC => (music_score + 0.12, asmr_score),
        MODE_VOCAL => (music_score, asmr_score + 0.12),
        _ => (music_score, asmr_score),
    };

    if music_score > asmr_score + 0.16 {
        MODE_MUSIC
    } else if asmr_score > music_score + 0.10 {
        MODE_VOCAL
    } else if previous_mode == MODE_MUSIC || previous_mode == MODE_VOCAL {
        previous_mode
    } else {
        MODE_VOCAL
    }
}

/// 模式编号 → 中文名 (GUI/日志共用)。
pub fn mode_name(mode: u8) -> &'static str {
    match mode {
        MODE_MUSIC => "BGM 段",
        MODE_VOCAL => "人声/细节段",
        MODE_QUIET => "安静段",
        _ => "游戏段",
    }
}

/* ═══════════════ 预设 (一键手感; 字段与 AudioHapticsConfig 同名) ═══════════════ */

/// 一个预设 = 一组可直接写进 config 的参数值。
#[derive(Debug, Clone, PartialEq)]
pub struct Preset {
    pub name: &'static str,
    pub master_gain_pct: u32,
    pub low_gain_pct: u32,
    pub high_gain_pct: u32,
    pub punch_pct: u32,
    pub mask_threshold: u32,
    pub adaptive_threshold: bool,
    pub auto_profile: bool,
    pub music_mask_pct: u32,
    pub quiet_mask: bool,
    pub rhythm_pct: u32,
    pub texture_pct: u32,
    pub attack_pct: u32,
    pub release_pct: u32,
    pub dead_zone_pct: u32,
    pub map_max: u32,
    pub dual_motor: bool,
    pub vocal_only: bool,
    pub bass_high_hz: u32,
    pub vocal_low_hz: u32,
    pub vocal_high_hz: u32,
}

/// ★R2.19c B/C 智能模式内置预设 (顺序即 UI 展示顺序; 第一项 = 默认推荐档)。
///
/// ★R2.19 精简为三档: 只保留「清晰音效」「全频强烈」「测试全0」。
/// ★R2.19c 修正: 精简**只适用于 B/C 智能模式**；A 经典模式仍用下面那份
/// 六档原始预设（见 `CLASSIC_PRESETS`），名字与参数一个都没动。
/// 末尾「测试全0」= 总强度 0% (引擎在跑但完全不震), 排障用。
pub const PRESETS: &[Preset] = &[
    Preset {
        name: "清晰音效",
        // ★R2.19 默认推荐档: 只留中频 (人声 + 技能/刀剑音效), 低频轰鸣与 BGM 压低,
        // 所以听起来"清晰"。参数沿用原第一档 (数值不变, 只改名)。
        master_gain_pct: 72,
        low_gain_pct: 100,
        high_gain_pct: 100,
        punch_pct: 123,
        mask_threshold: 260,
        adaptive_threshold: true,
        auto_profile: false,
        music_mask_pct: 40,
        quiet_mask: true,
        rhythm_pct: 0,
        texture_pct: 30,
        attack_pct: 38,
        release_pct: 12,
        dead_zone_pct: 5,
        map_max: 4200,
        dual_motor: false,
        vocal_only: true,
        bass_high_hz: 520,
        vocal_low_hz: 650,
        vocal_high_hz: 3600,
    },
    Preset {
        name: "全频强烈",
        // xbox6 全频档: 不做任何屏蔽, 所有声音直接跟 (AudioVibration 裸手感)。
        master_gain_pct: 100,
        low_gain_pct: 100,
        high_gain_pct: 100,
        punch_pct: 82,
        mask_threshold: 180,
        adaptive_threshold: false,
        auto_profile: false,
        music_mask_pct: 0,
        quiet_mask: false,
        rhythm_pct: 0,
        texture_pct: 0,
        attack_pct: 58,
        release_pct: 22,
        dead_zone_pct: 4,
        map_max: 6000,
        dual_motor: true,
        vocal_only: false,
        bass_high_hz: 700,
        vocal_low_hz: 600,
        vocal_high_hz: 4200,
    },
    Preset {
        name: "测试全0",
        // 对齐震动区的全0测试档: 总强度 0% → 引擎在跑但完全不震。
        // 用途: 验证"不震是音频引擎关了还是手柄/驱动问题" (自检仍会震 = 马达链正常)。
        master_gain_pct: 0,
        low_gain_pct: 100,
        high_gain_pct: 100,
        punch_pct: 123,
        mask_threshold: 260,
        adaptive_threshold: true,
        auto_profile: false,
        music_mask_pct: 40,
        quiet_mask: true,
        rhythm_pct: 0,
        texture_pct: 30,
        attack_pct: 38,
        release_pct: 12,
        dead_zone_pct: 5,
        map_max: 4200,
        dual_motor: false,
        vocal_only: true,
        bass_high_hz: 520,
        vocal_low_hz: 650,
        vocal_high_hz: 3600,
    },
];

/// ★R2.19c A 经典模式内置预设 —— R2.19 之前那份六档，**参数原样保留**。
///
/// Owner 只要求精简 B/C 智能模式的预设；经典模式是被误伤的。这里的数值逐字段
/// 抄自 R2.19 之前的 `PRESETS`，不要跟着 B/C 的改名/精简调整。
/// ★R2.19d 按 Owner 要求只改标签：首档「人声清晰」→「音效清晰」，参数一字不动。
/// 顺序即经典模式宫格的展示顺序，第一项 = 经典模式推荐档。
pub const CLASSIC_PRESETS: &[Preset] = &[
    Preset {
        name: "音效清晰",
        // v24.61 实测最佳档: 只跟人声频段, BGM/环境音几乎不进 (R2.19d 仅改名)。
        master_gain_pct: 72,
        low_gain_pct: 100,
        high_gain_pct: 100,
        punch_pct: 123,
        mask_threshold: 260,
        adaptive_threshold: true,
        auto_profile: false,
        music_mask_pct: 40,
        quiet_mask: true,
        rhythm_pct: 0,
        texture_pct: 30,
        attack_pct: 38,
        release_pct: 12,
        dead_zone_pct: 5,
        map_max: 4200,
        dual_motor: false,
        vocal_only: true,
        bass_high_hz: 520,
        vocal_low_hz: 650,
        vocal_high_hz: 3600,
    },
    Preset {
        name: "轻柔细腻",
        // 强扩张曲线 + 微颤纹理, 轻声内容也有细腻反馈。
        master_gain_pct: 52,
        low_gain_pct: 100,
        high_gain_pct: 100,
        punch_pct: 146,
        mask_threshold: 340,
        adaptive_threshold: true,
        auto_profile: true,
        music_mask_pct: 40,
        quiet_mask: true,
        rhythm_pct: 30,
        texture_pct: 50,
        attack_pct: 24,
        release_pct: 8,
        dead_zone_pct: 6,
        map_max: 4800,
        dual_motor: false,
        vocal_only: true,
        bass_high_hz: 480,
        vocal_low_hz: 700,
        vocal_high_hz: 3300,
    },
    Preset {
        name: "游戏强劲",
        // 打击感档: 阈值/满量程/曲线/频带来自用户实机调校；屏蔽层全开。
        master_gain_pct: 67,
        low_gain_pct: 100,
        high_gain_pct: 100,
        punch_pct: 82,
        mask_threshold: 400,
        adaptive_threshold: true,
        auto_profile: true,
        music_mask_pct: 60,
        quiet_mask: true,
        rhythm_pct: 66,
        texture_pct: 20,
        attack_pct: 75,
        release_pct: 10,
        dead_zone_pct: 4,
        map_max: 6000,
        dual_motor: true,
        vocal_only: false,
        bass_high_hz: 750,
        vocal_low_hz: 600,
        vocal_high_hz: 4200,
    },
    Preset {
        name: "低频沉浸",
        // 双马达主低频, 看电影/大场面用。
        master_gain_pct: 86,
        low_gain_pct: 120,
        high_gain_pct: 80,
        punch_pct: 104,
        mask_threshold: 220,
        adaptive_threshold: true,
        auto_profile: false,
        music_mask_pct: 20,
        quiet_mask: true,
        rhythm_pct: 80,
        texture_pct: 10,
        attack_pct: 46,
        release_pct: 16,
        dead_zone_pct: 4,
        map_max: 5200,
        dual_motor: true,
        vocal_only: false,
        bass_high_hz: 640,
        vocal_low_hz: 600,
        vocal_high_hz: 4000,
    },
    Preset {
        name: "全频强劲",
        // 不做任何屏蔽, 所有声音直接跟 (AudioVibration 裸手感)。
        master_gain_pct: 100,
        low_gain_pct: 100,
        high_gain_pct: 100,
        punch_pct: 82,
        mask_threshold: 180,
        adaptive_threshold: false,
        auto_profile: false,
        music_mask_pct: 0,
        quiet_mask: false,
        rhythm_pct: 0,
        texture_pct: 0,
        attack_pct: 58,
        release_pct: 22,
        dead_zone_pct: 4,
        map_max: 6000,
        dual_motor: true,
        vocal_only: false,
        bass_high_hz: 700,
        vocal_low_hz: 600,
        vocal_high_hz: 4200,
    },
    Preset {
        name: "测试版(全0)",
        // 总强度 0% → 引擎在跑但完全不震 (排障用)。
        master_gain_pct: 0,
        low_gain_pct: 100,
        high_gain_pct: 100,
        punch_pct: 123,
        mask_threshold: 260,
        adaptive_threshold: true,
        auto_profile: false,
        music_mask_pct: 40,
        quiet_mask: true,
        rhythm_pct: 0,
        texture_pct: 30,
        attack_pct: 38,
        release_pct: 12,
        dead_zone_pct: 5,
        map_max: 4200,
        dual_motor: false,
        vocal_only: true,
        bass_high_hz: 520,
        vocal_low_hz: 650,
        vocal_high_hz: 3600,
    },
];

/// ★D 模式 Xbox 原版预设（2026-12-06 架构修正）。
///
/// D 模式走 **独立 XBOX 音频算法**（参考计算核心的 `xbox.*` 路线），
/// 不是 B 模式的频带跟随增强层，也不再声称本表对应原版的
/// lowpass / envelope / multiband —— 那三种是飞智系触觉模式，
/// 与 Xbox 原版路线无关；下面四档沿用旧 D 档名只是为了配置兼容。
///
/// 参数策略（集成/wrapper 注意）：
/// - 首档「Xbox 均衡」= 原版核心参数（基础强度 1.00 / 双马达开 / 8ms 周期 /
///   增益 1.50 / 死区 0.10 / 输出门限 54 / 响应曲线 1.28 / 起振 3ms / 释放 20ms）；
/// - 其余档一律是 **Xbox 参数变体**，不是别的算法；
/// - 所有档位名与 punch/music/attack/release/dual 数值是预设指纹，**不要改**，
///   否则旧配置与 wrapper 的档位识别会断。
pub const XBOX_PRESETS: &[Preset] = &[
    Preset {
        name: "XBOX 均衡自然",
        master_gain_pct: 100,  // 原版基础强度 1.00
        low_gain_pct: 100,
        high_gain_pct: 100,
        punch_pct: 100,        // 指纹（默认档）
        mask_threshold: 300,   // 指纹（默认档）
        adaptive_threshold: true,
        auto_profile: true,    // 指纹（默认档）
        music_mask_pct: 45,    // 指纹（默认档；原版无 BGM 开关）
        quiet_mask: true,      // 指纹（默认档）
        rhythm_pct: 60,        // 指纹（默认档）
        texture_pct: 25,
        attack_pct: 45,        // 指纹（默认档）
        release_pct: 14,       // 指纹（默认档）
        dead_zone_pct: 4,
        map_max: 5000,         // 指纹（默认档）
        dual_motor: true,      // 原版双马达开
        vocal_only: false,
        bass_high_hz: 750,     // 指纹（默认档）
        vocal_low_hz: 600,
        vocal_high_hz: 4200,
    },
    Preset {
        name: "XBOX 打击强劲",
        // Xbox 参数变体：更偏短促、手感更硬（不是原版 lowpass/envelope/multiband）。
        master_gain_pct: 100,
        low_gain_pct: 100,
        high_gain_pct: 100,
        punch_pct: 135,        // 变体指纹（勿改）
        mask_threshold: 360,
        adaptive_threshold: true,
        auto_profile: false,
        music_mask_pct: 65,    // 变体指纹（勿改）
        quiet_mask: true,
        rhythm_pct: 85,
        texture_pct: 15,
        attack_pct: 62,        // 变体指纹（勿改）
        release_pct: 8,        // 变体指纹（勿改）
        dead_zone_pct: 6,
        map_max: 5600,
        dual_motor: true,      // 变体指纹（勿改）
        vocal_only: false,
        bass_high_hz: 820,
        vocal_low_hz: 600,
        vocal_high_hz: 4200,
    },
    Preset {
        name: "XBOX 久玩轻松",
        // Xbox 参数变体：整体更轻、更平缓（不是原版算法模式）。
        master_gain_pct: 75,
        low_gain_pct: 100,
        high_gain_pct: 95,
        punch_pct: 82,
        mask_threshold: 260,
        adaptive_threshold: true,
        auto_profile: true,
        music_mask_pct: 80,
        quiet_mask: true,
        rhythm_pct: 35,
        texture_pct: 20,
        attack_pct: 38,
        release_pct: 22,
        dead_zone_pct: 5,
        map_max: 4200,
        dual_motor: true,
        vocal_only: false,
        bass_high_hz: 700,
        vocal_low_hz: 600,
        vocal_high_hz: 4200,
    },
    /* ── 以下四档为 Xbox 参数变体；沿用旧 D 档名只为配置兼容（旧 Config.toml 能对上号），
     *    不代表原版 lowpass / envelope / multiband 语义。 ── */
    Preset {
        name: "XBOX 轻柔舒缓",
        // Xbox 柔和变体：起振更柔、收尾更长，整体轻一些。
        master_gain_pct: 65,
        low_gain_pct: 100,
        high_gain_pct: 100,
        punch_pct: 70,
        mask_threshold: 320,
        adaptive_threshold: true,
        auto_profile: true,
        music_mask_pct: 60,
        quiet_mask: true,
        rhythm_pct: 40,
        texture_pct: 10,
        attack_pct: 35,
        release_pct: 20,
        dead_zone_pct: 6,
        map_max: 4600,
        dual_motor: true,
        vocal_only: false,
        bass_high_hz: 500,     // 变体指纹（勿改）
        vocal_low_hz: 600,
        vocal_high_hz: 2800,
    },
    Preset {
        name: "XBOX 余震绵长",
        // Xbox 饱满变体：起振更柔、余韵更长，震感更绵。
        master_gain_pct: 90,
        low_gain_pct: 100,
        high_gain_pct: 95,
        punch_pct: 95,
        mask_threshold: 280,
        adaptive_threshold: true,
        auto_profile: false,
        music_mask_pct: 50,
        quiet_mask: true,
        rhythm_pct: 55,
        texture_pct: 35,
        attack_pct: 25,
        release_pct: 30,
        dead_zone_pct: 4,
        map_max: 5000,
        dual_motor: false,     // 双马达同步变体（指纹，勿改）
        vocal_only: false,
        bass_high_hz: 700,
        vocal_low_hz: 600,
        vocal_high_hz: 4200,
    },
    Preset {
        name: "XBOX 厚重有力",
        // Xbox 厚重变体：整体更重、冲击更有分量。
        master_gain_pct: 95,
        low_gain_pct: 115,
        high_gain_pct: 80,
        punch_pct: 120,
        mask_threshold: 340,
        adaptive_threshold: true,
        auto_profile: false,
        music_mask_pct: 70,
        quiet_mask: true,
        rhythm_pct: 75,
        texture_pct: 20,
        attack_pct: 58,
        release_pct: 12,
        dead_zone_pct: 5,
        map_max: 5400,
        dual_motor: true,
        vocal_only: false,
        bass_high_hz: 850,
        vocal_low_hz: 600,
        vocal_high_hz: 4200,
    },
    Preset {
        name: "XBOX 音效清晰",
        // Xbox 干脆变体：起振快、收得干净，背景残留少。
        master_gain_pct: 95,
        low_gain_pct: 100,
        high_gain_pct: 100,
        punch_pct: 115,
        mask_threshold: 300,
        adaptive_threshold: true,
        auto_profile: false,
        music_mask_pct: 75,
        quiet_mask: true,
        rhythm_pct: 65,
        texture_pct: 12,
        attack_pct: 68,        // 快起（变体指纹）
        release_pct: 6,        // 快落（变体指纹）
        dead_zone_pct: 7,
        map_max: 5200,
        dual_motor: true,
        vocal_only: false,
        bass_high_hz: 750,
        vocal_low_hz: 600,
        vocal_high_hz: 4200,
    },
];

/// 按名字取 Xbox 预设（D 模式用）。
pub fn xbox_preset_by_name(name: &str) -> Option<&'static Preset> {
    let id = xbox_profile_id_for_name(name)?;
    let index = ["balanced", "impact", "sustain", "soft", "full", "heavy", "crisp"]
        .iter().position(|&value| value == id)?;
    XBOX_PRESETS.get(index)
}

/// 稳定身份与新旧显示名兼容；算法不再依赖显示文案。
pub fn xbox_profile_id_for_name(name: &str) -> Option<&'static str> {
    Some(match name {
        "Xbox 均衡" | "XBOX 均衡自然" => "balanced",
        "Xbox 冲击" | "XBOX 打击强劲" => "impact",
        "Xbox 持久" | "XBOX 久玩轻松" => "sustain",
        "D 低通柔和" | "XBOX 轻柔舒缓" => "soft",
        "D 包络饱满" | "XBOX 余震绵长" => "full",
        "D 多频厚重" | "XBOX 厚重有力" => "heavy",
        "D 干净利落" | "XBOX 音效清晰" => "crisp",
        _ => return None,
    })
}

/// E 影音使用总强度、三条频段轨、左右强度和起振门槛。其余字段仅用于兼容共享预设格式。
const fn cinema_preset(name: &'static str, master_gain_pct: u32, mask_threshold: u32) -> Preset {
    Preset {
        name,
        master_gain_pct,
        low_gain_pct: 100,
        high_gain_pct: 100,
        mask_threshold,
        ..PRESETS[1]
    }
}

pub const CINEMA_PRESETS: &[Preset] = &[
    cinema_preset("影院标准", 100, 200),
    cinema_preset("夜间轻柔", 55, 320),
    cinema_preset("动作增强", 130, 150),
];

/// A 经典、B/C 智能与事件、D Xbox、E 影音各自使用对应的内置表。
pub fn presets_for_mode(mode: u8) -> &'static [Preset] {
    use crate::state::audio_state::{AUDIO_ALGO_A, AUDIO_ALGO_D, AUDIO_ALGO_E};
    match mode {
        AUDIO_ALGO_A => CLASSIC_PRESETS,
        AUDIO_ALGO_D => XBOX_PRESETS,
        AUDIO_ALGO_E => CINEMA_PRESETS,
        _ => PRESETS,
    }
}

/// 受保护的内置预设名 (不允许被自定义保存覆盖/删除; 所有表的全部内置名都受保护 ——
/// 内置预设永远在代码里, 想改手感请另存新名字)。
pub fn is_protected_preset(name: &str) -> bool {
    preset_by_name(name).is_some()
}

/// ★R2.19 从 B/C 精简掉的内置档名（B/C 配置迁移时落成"自定义"，参数原样保留）。
/// 这几档在 A 经典模式里仍然完整存在（见 `CLASSIC_PRESETS`）。
pub const RETIRED_PRESETS: &[&str] = &["轻柔细腻", "游戏强劲", "低频沉浸"];

/// ★R2.19 旧预设名 → 现行名（B/C 智能模式配置迁移用）。
///
/// 只改**标签**，不动任何参数 —— 用户配置里的数值是他当时听到的手感，
/// 改名不该把声音一起改掉。返回 `None` = 该名字在 B/C 智能模式没有对应档
/// （轻柔细腻/游戏强劲/低频沉浸只在 A 经典表里存在），由调用方落成"自定义"。
/// 左列是**旧名**，只在这里出现一次用于识别；B/C 界面/文档一律用新名。
/// R2.19d 起「人声清晰」「音效清晰」都归入 B/C 的「清晰音效」：前者是 R2.19 前
/// 的经典名，后者是 R2.19d 的经典新名，切到 B/C 时都要落到同一档。
pub fn migrate_preset_name(old: &str) -> Option<&'static str> {
    match old {
        "人声清晰" | "音效清晰" => Some("清晰音效"),
        "全频强劲" => Some("全频强烈"),
        "测试版(全0)" => Some("测试全0"),
        "清晰音效" | "全频强烈" | "测试全0" => Some(preset_by_name(old)?.name),
        _ => None,
    }
}

/// 按当前震动模式迁移配置里的预设**标签**（纯字符串操作，不依赖 config 类型 ——
/// `config.rs` 必须保持叶子模块，不能反向引用本模块）。
///
/// - A 经典：把 R2.19 的三档新名还原成经典表里的名字（参数完全相同），
///   R2.19 前的「人声清晰」与 R2.19d 起的「音效清晰」是同一档，统一落成新名；
///   经典表本来就有的其他档名一律不动。
/// - B/C 智能：旧名 → 新名；被精简掉的档落成「自定义」（参数不动）。
/// - D 原版 Xbox：Xbox 档名不参与 B/C 迁移，原样保留（切 D 时由 GUI 首次应用「Xbox 均衡」）。
///
/// 只改标签、不动参数：用户听到的手感不该因为改名而变。
/// 调用点 = 两个装配根（`main.rs` / `src/lite.rs`）载入配置之后。
pub fn migrate_preset_label(label: &mut String, mode: u8) {
    use crate::state::audio_state::{AUDIO_ALGO_A, AUDIO_ALGO_E};
    if mode == AUDIO_ALGO_E { return; }
    let cur = label.clone();
    if mode == AUDIO_ALGO_A {
        let classic = match cur.as_str() {
            // R2.19 误迁来的 B/C 名，以及 R2.19 前的经典旧名，都统一到 R2.19d 新名。
            "清晰音效" | "人声清晰" => Some("音效清晰"),
            "全频强烈" => Some("全频强劲"),
            "测试全0" => Some("测试版(全0)"),
            _ => None,
        };
        if let Some(old) = classic {
            *label = old.to_string();
        }
        return;
    }
    if let Some(new_name) = migrate_preset_name(&cur) {
        *label = new_name.to_string();
    } else if RETIRED_PRESETS.contains(&cur.as_str()) {
        /* 只对"B/C 已下线的内置档"改名；用户自己的预设名必须原样保留 */
        *label = "自定义".to_string();
    }
}

/// 按名字取预设，包含 Xbox 旧别名。
pub fn preset_by_name(name: &str) -> Option<&'static Preset> {
    if let Some(preset) = xbox_preset_by_name(name) { return Some(preset); }
    PRESETS
        .iter()
        .chain(CLASSIC_PRESETS.iter())
        .chain(XBOX_PRESETS.iter())
        .chain(CINEMA_PRESETS.iter())
        .find(|p| p.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn punch_gamma_endpoints_match_doc_table() {
        assert!((punch_gamma(0) - 0.45).abs() < 1e-6);
        assert!((punch_gamma(100) - 1.0).abs() < 1e-6);
        assert!((punch_gamma(200) - 2.20).abs() < 1e-6);
        assert!((punch_gamma(82) - 0.901).abs() < 0.01, "默认档 ≈0.90");
        assert!((punch_gamma(146) - 1.552).abs() < 0.01);
    }

    #[test]
    fn map_value_gamma_matches_xbox6_reference() {
        // 与 xbox6.py map_value_gamma 的数值一致性 (手算采样点):
        // value=2100, thr=400, in_max=6000, gamma=0.9:
        // normalized = (2100-400)/5600 = 0.30357; 0.30357^0.9 = e^(0.9·ln 0.30357) ≈ 0.3420
        let v = map_value_gamma(2100.0, 400.0, 6000.0, 0.9);
        assert!((v - 0.3420).abs() < 0.002, "实际 {v}");
        assert_eq!(map_value_gamma(400.0, 400.0, 6000.0, 0.9), 0.0, "门槛值归零");
        assert_eq!(map_value_gamma(100.0, 400.0, 6000.0, 0.9), 0.0, "门槛以下归零");
        let full = map_value_gamma(60000.0, 400.0, 6000.0, 0.9);
        assert!((full - 1.0).abs() < 1e-6, "超过满量程截为 1");
    }

    #[test]
    fn smooth_signal_uses_attack_when_rising_release_when_falling() {
        let up = smooth_signal(0.0, 1.0, 0.5, 0.1);
        assert!((up - 0.5).abs() < 1e-6, "上升走 attack");
        let down = smooth_signal(1.0, 0.0, 0.5, 0.1);
        assert!((down - 0.9).abs() < 1e-6, "下降走 release");
    }

    #[test]
    fn classify_content_matches_xbox6_branches() {
        // 安静: total < 55
        assert_eq!(classify_content(30.0, 10.0, 5.0, 0.0, 0), MODE_QUIET);
        // 鼓点型 (低频占比大 + 爆发度高) → 音乐
        // music = (2400/3000)*1.25 + 0.8*1.65 = 1.0 + 1.32 = 2.32
        // asmr  = (500/3000)*1.15 + (1-1)*0.55 - 0.8*0.45 = 0.192 - 0.36 = -0.168
        let m = classify_content(3000.0, 500.0, 2400.0, 0.8, MODE_NORMAL);
        assert_eq!(m, MODE_MUSIC, "低频+爆发 → 音乐");
        // 平滑人声 (人声占比大, 无爆发) → 人声细节
        // music = (60/800)*1.25 + 0.02*1.65 = 0.094 + 0.033 = 0.127
        // asmr  = (700/800)*1.15 + (1-0.048)*0.55 - 0.075*0.45 = 1.0125 + 0.524 - 0.034 = 1.50
        let v = classify_content(800.0, 700.0, 60.0, 0.02, MODE_NORMAL);
        assert_eq!(v, MODE_VOCAL, "人声主导+无爆发 → 人声细节");
        // 滞回: 上一拍是音乐, 分数接近时保持音乐
        let keep = classify_content(800.0, 600.0, 300.0, 0.3, MODE_MUSIC);
        assert_eq!(keep, MODE_MUSIC, "滞回应保持音乐态");
    }

    #[test]
    fn presets_cover_all_names_and_defaults_are_tuned() {
        assert_eq!(PRESETS.len(), 3, "★R2.19 精简为三档");
        for p in PRESETS {
            assert!(!p.name.is_empty());
            assert!(p.mask_threshold <= 1200 && p.map_max >= 1000);
            assert!(
                p.bass_high_hz <= p.vocal_high_hz,
                "预设 {} 频带配置颠倒",
                p.name
            );
        }
        // ★R2.19: 第一项 = 默认推荐档「清晰音效」
        assert_eq!(PRESETS[0].name, "清晰音效");
        assert!(is_protected_preset("清晰音效") && is_protected_preset("测试全0"));
        assert!(!is_protected_preset("我的手感"));
        // 全0测试档: 总强度 0% → 引擎在跑但完全不震
        let z = preset_by_name("测试全0").expect("全0档存在");
        assert_eq!(z.master_gain_pct, 0, "全0档总强度必须为 0");
        // 旧名迁移: 改名 → 对应新名; 已下线的档 → None (调用方落成"自定义")
        assert_eq!(migrate_preset_name("人声清晰"), Some("清晰音效"));
        assert_eq!(migrate_preset_name("音效清晰"), Some("清晰音效"));
        assert_eq!(migrate_preset_name("全频强劲"), Some("全频强烈"));
        assert_eq!(migrate_preset_name("测试版(全0)"), Some("测试全0"));
        assert_eq!(migrate_preset_name("清晰音效"), Some("清晰音效"));
        assert_eq!(migrate_preset_name("游戏强劲"), None);
    }

    #[test]
    fn classic_mode_keeps_all_six_presets() {
        use crate::state::audio_state::{AUDIO_ALGO_A, AUDIO_ALGO_B, AUDIO_ALGO_C};
        assert_eq!(CLASSIC_PRESETS.len(), 6, "A 经典模式不删预设");
        assert_eq!(presets_for_mode(AUDIO_ALGO_A).len(), 6);
        assert_eq!(presets_for_mode(AUDIO_ALGO_B).len(), 3);
        assert_eq!(presets_for_mode(AUDIO_ALGO_C).len(), 3);
        // ★D 模式用 Xbox 预设表（参考计算核心 xbox.* 维度重标定）
        assert_eq!(XBOX_PRESETS.len(), 7);
        assert!(xbox_preset_by_name("Xbox 冲击").is_some());
        assert!(xbox_preset_by_name("D 多频厚重").is_some());
        assert!(xbox_preset_by_name("D 干净利落").is_some());
        assert!(xbox_preset_by_name("不存在").is_none());
        assert_eq!(
            CLASSIC_PRESETS[0].name, "音效清晰",
            "R2.19d Owner 要求经典推荐档改名；参数不变"
        );
        for name in ["音效清晰", "轻柔细腻", "游戏强劲", "低频沉浸", "全频强劲", "测试版(全0)"] {
            assert!(
                CLASSIC_PRESETS.iter().any(|p| p.name == name),
                "经典档 {name} 必须存在"
            );
            assert!(is_protected_preset(name), "经典档 {name} 必须受保护");
        }
        // R2.19 前的实测档参数逐字段保留（防止以后跟 B/C 改名一起漂移）
        let g = preset_by_name("游戏强劲").expect("经典打击档存在");
        assert_eq!(g.mask_threshold, 400);
        assert_eq!(g.map_max, 6000);
        assert!(g.adaptive_threshold && g.auto_profile);
        let z = preset_by_name("测试版(全0)").expect("经典全0档存在");
        assert_eq!(z.master_gain_pct, 0);
    }

    #[test]
    fn preset_label_migration_is_mode_scoped() {
        use crate::state::audio_state::{AUDIO_ALGO_A, AUDIO_ALGO_B};
        // A 经典：R2.19 改过的名字还原为经典名；首档统一到 R2.19d 的「音效清晰」
        for (from, to) in [
            ("清晰音效", "音效清晰"),
            ("人声清晰", "音效清晰"),
            ("全频强烈", "全频强劲"),
            ("测试全0", "测试版(全0)"),
        ] {
            let mut label = from.to_string();
            migrate_preset_label(&mut label, AUDIO_ALGO_A);
            assert_eq!(label, to);
        }
        // A 经典：原本的经典档名与自建名一律不动
        for keep in ["音效清晰", "轻柔细腻", "游戏强劲", "低频沉浸", "我的手感"] {
            let mut label = keep.to_string();
            migrate_preset_label(&mut label, AUDIO_ALGO_A);
            assert_eq!(label, keep);
        }
        // B/C：旧名迁到新名；被精简的档落成自定义
        for old in ["人声清晰", "音效清晰"] {
            let mut label = old.to_string();
            migrate_preset_label(&mut label, AUDIO_ALGO_B);
            assert_eq!(label, "清晰音效", "A 档名切到 B/C 必须落到同一档");
        }
        let mut label = "低频沉浸".to_string();
        migrate_preset_label(&mut label, AUDIO_ALGO_B);
        assert_eq!(label, "自定义");
    }
}
