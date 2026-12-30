//! Application configuration management.
//!
//! Handles loading, saving, and validation of application settings
//! including key mappings and runtime parameters.

use serde::{Deserialize, Serialize};
use smallvec::SmallVec;
use std::convert::Infallible;
use std::{collections::HashMap, fs, path::Path, str::FromStr};

use crate::i18n::Language;

pub mod audio_snapshot;
pub use audio_snapshot::{AudioModeSnapshot, AudioModeSnapshots};

/// Device API preference for input handling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Default)]
pub enum DeviceApiPreference {
    /// Auto-detect best API.
    #[default]
    Auto,
    /// Force XInput.
    XInput,
    /// Force Raw Input.
    RawInput,
}

/// XInput capture mode strategy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Default)]
pub enum XInputCaptureMode {
    /// Captures the most sustained input pattern.
    MostSustained,
    /// Captures the last stable input before release.
    LastStable,
    /// Prioritizes diagonal directions over straight directions with combo key support.
    #[default]
    DiagonalPriority,
}

impl FromStr for XInputCaptureMode {
    type Err = Infallible;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "LastStable" => Ok(Self::LastStable),
            "DiagonalPriority" => Ok(Self::DiagonalPriority),
            _ => Ok(Self::default()),
        }
    }
}

impl XInputCaptureMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::MostSustained => "MostSustained",
            Self::LastStable => "LastStable",
            Self::DiagonalPriority => "DiagonalPriority",
        }
    }

    pub fn all_modes() -> &'static [XInputCaptureMode] {
        &[
            XInputCaptureMode::MostSustained,
            XInputCaptureMode::LastStable,
            XInputCaptureMode::DiagonalPriority,
        ]
    }
}

/// Vibration configuration (DFO battle events -> gamepad motors).
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
pub struct VibrationConfig {
    /// Master switch for vibration feedback
    #[serde(default = "default_vib_true")]
    pub enabled: bool,
    /// Advanced tuning switch (default off: only base params take effect)
    #[serde(default)]
    pub advanced_enabled: bool,
    /// Left motor global gain % (motor zone)
    #[serde(default = "default_vib_100")]
    pub motor_l_gain: u32,
    /// Right motor global gain % (motor zone)
    #[serde(default = "default_vib_100")]
    pub motor_r_gain: u32,
    /// Per-base-item L/R weights %: 13 items x [L,R] = 26
    /// 0=总闸,1=攻击频率,2=强度上限,3=衰减,4=连击,5=节奏,
    /// 6=通用飘字,7=DOT,8=特效,9=状态,10=特殊,11=命中,12=受击
    #[serde(default = "default_vib_item_lr", with = "vib_arr26")]
    pub item_lr: [u32; 26],
    /// Per-rank-event L/R weights %: 15 rank events x [L,R] = 30
    /// idx 0=评分点 1=闪避 2=暴击 3=破招 4=背击 5=最终击杀 6=凌空 7=命中第一击
    ///     8=增益叠加 9=释放技能 10=镜头震动 11=移动 12=技能震动 13=暴击特写 14=怪物死亡
    #[serde(default = "default_vib_rank_lr", with = "vib_arr30")]
    pub rank_lr: [u32; 30],
    /// 15 项评分细分事件独立强度 % (rank_type_gain, 0=关闭)
    #[serde(default = "default_vib_rank_gain", with = "vib_arr15")]
    pub rank_type_gain: [u32; 15],
    /// 评分等级强度 % (rank_level_gain)
    #[serde(default = "default_vib_100")]
    pub rank_level_gain: u32,
    /// 评分事件满幅脉冲时长 ms (rank_duration)
    #[serde(default = "default_vib_rank_dur")]
    pub rank_duration: u32,
    /// Random intensity variation % around cap (0 = off, N = ±N%)
    #[serde(default)]
    pub random_gain: u32,
    /// Output smoothing % (v22.3: 一阶低通抑制低频嗡嗡声, 0=无, 高=柔)
    #[serde(default = "default_vib_55")]
    pub out_smooth: u32,
    /// 独立测试模式 (v24.2: 开 = 评分/移动通道独立于全局总调整, 便于单通道测试;
    /// 关 = 全局总调整应用到所有通道)
    #[serde(default)]
    pub independent_test: bool,
    /// 移动持续震动独立于全局强度 (v24.5: 默认开, 移动一直在走,
    /// 吃全局强度容易直接没有震动; 关 = 移动也受全局总调整/强度上限约束)
    #[serde(default = "default_vib_move_indep")]
    pub move_independent: bool,
    /// 评分动态衰减 (类鬼泣, v29): 攻击提升评级/停手衰减,
    /// 最高评级反馈 = 预设参数 ×1.2, 最低档保底 0.6 (不失去基础反馈)
    #[serde(default = "default_vib_rank_decay")]
    pub rank_decay_enabled: bool,
    /// 输出低强度死区 % (v29.2: 主通道输出低于此值归 0, 消除马达低强度嗡声;
    /// 默认 3, 建议 2-8, 过高会吃掉轻反馈)
    #[serde(default = "default_vib_3")]
    pub out_threshold: u32,
    /// 输出动态范围重映射 (v30, Xbox360/ERM 适配): 非零输出映射到
    /// [remap_min, 100] 区间, 保证转子一定转起来 (轻反馈不再被死区吞掉)
    #[serde(default = "default_vib_true")]
    pub remap_enabled: bool,
    /// 重映射最小输出 % (与死区一致, 默认 28)
    #[serde(default = "default_vib_28")]
    pub remap_min: u32,
    /// 马达分工 (v30, Xbox360 风格): 轻反馈仅主导马达, 重反馈双马达
    #[serde(default = "default_vib_true")]
    pub split_enabled: bool,
    /// 分工分界 % (输出峰值低于此值为轻反馈 → 单马达)
    #[serde(default = "default_vib_split_thr")]
    pub split_thr: u32,
    /// 停手多久开始衰减 ms
    #[serde(default = "default_vib_rank_decay_delay")]
    pub rank_decay_delay_ms: u32,
    /// 衰减速度 级/秒
    #[serde(default = "default_vib_rank_decay_speed")]
    pub rank_decay_speed: u32,
    /// 最低反馈倍率 % (评级 0)
    #[serde(default = "default_vib_rank_decay_min")]
    pub rank_decay_min_mul: u32,
    /// 最高反馈倍率 % (评级 8, 满评分 SSS)
    #[serde(default = "default_vib_rank_decay_max")]
    pub rank_decay_max_mul: u32,
    /// 绝对震动频率 (v26: 开启后一切震动算法失效, 只在 时间-次数 内注入;
    /// 全局强度/强度上限仍可控制, 移动独立; 召唤专属 3s/6 次)
    #[serde(default)]
    pub abs_freq_enabled: bool,
    /// 绝对频率窗口 ms
    #[serde(default = "default_vib_abs_win")]
    pub abs_freq_window_ms: u32,
    /// 绝对频率窗口内最大注入次数
    #[serde(default = "default_vib_abs_max")]
    pub abs_freq_max: u32,
    /// 震动节流窗口 ms (v24: 限定窗口内最大注入次数, 0=禁用; 召唤师等狂震职业)
    #[serde(default)]
    pub throttle_window_ms: u32,
    /// 节流窗口内最大注入次数 (0=禁用)
    #[serde(default)]
    pub throttle_max_hits: u32,
    /// 密度激活时次数比例 % (v24.1: 狂震期收紧, 100=不收紧; 召唤师 20 → 1次/s)
    #[serde(default = "default_vib_100")]
    pub throttle_dense_ratio: u32,
    /// 群怪聚合·合并保留 % (v14.1, S1 老方案高级算法): 注入窗内事件按通道记账
    /// 不丢弃, 下一发兑现 (能量携带) —— 群怪洪流"单击变厚"而非"变密变吵"。
    /// 每记一笔保留强度 % (边际递减), **0 = 关闭聚合 (回到丢弃语义)**
    #[serde(default = "default_vib_merge_keep")]
    pub merge_keep: u32,
    /// 群怪聚合·合并封顶 % (记账+本击强度之和的上限, 100 = 老滑块满幅)
    #[serde(default = "default_vib_merge_cap")]
    pub merge_cap: u32,
    /// 群怪聚合·补发窗口 ms (记账到期无后续注入 → tick 补发收尾脉冲, 0=不补发)
    #[serde(default = "default_vib_merge_hold")]
    pub merge_hold: u32,
    /// 命中限频·窗口内最多生效次数 (v14.2, S1 高级算法, 仅普通命中通道):
    /// 窗口秒内命中脉冲超过此数后, 超额命中不再单独注入而是**全额记账**进
    /// 聚合能量 (下一发兑现变厚/到期补发收尾) —— 频率上限转化为厚度,
    /// 每一击都不丢。**0 = 关闭限频**
    #[serde(default = "default_vib_hitcap_max")]
    pub hitcap_max: u32,
    /// 命中限频·窗口 ms (配合 hitcap_max 的翻滚窗口)
    #[serde(default = "default_vib_hitcap_win")]
    pub hitcap_win_ms: u32,
    /// 命中聚合窗 ms (v15.2, 仅 S1 命中通道): 群怪一刀产生多条命中事件
    /// (每怪一条), 窗内全部记账合并 —— **一刀只震一下 (更厚)**, 能量不丢。
    /// 默认 60; 调大 = 一刀多怪更彻底地合并
    #[serde(default = "default_vib_hitmerge")]
    pub hitmerge_ms: u32,
    /// 持续压制·触发秒数 (v15.3, 仅 S1 命中通道): 命中限频持续咬合该秒数后,
    /// 命中震动自动再降一档 (狂战士血之狂暴等持续性双倍打击的自动降温)。
    /// **0 = 关闭持续压制**
    #[serde(default = "default_vib_sustain_secs")]
    pub sustain_secs: u32,
    /// 持续压制·降幅 % (咬合超时后命中震动额外降低的比例)
    #[serde(default = "default_vib_sustain_reduce")]
    pub sustain_reduce: u32,
    /// 脉冲落地·阈值 % (v15, S1 高级算法): 高负载期 (密度自适应激活/命中限频
    /// 咬合) 衰减尾巴降到本脉冲峰值的此比例即归零, 脉冲间出真静音。
    /// **0 = 关闭落地** (维持自然衰减尾巴)
    #[serde(default = "default_vib_tail_land")]
    pub tail_land_pct: u32,
    /// 怪物异常反馈·强度 % (v15, 仅 S1/ACT 路线): 怪物身上出血/中毒等异常
    /// 状态跳字的独立强度 (0x04 通道, 从"装备特效"彻底拆出, S4 不走此通道)。
    /// 注意 S1 有重映射 20% 抬底: 1 实感约 20% 满幅, **0 = 完全关闭**
    #[serde(default = "default_vib_monster_abnormal")]
    pub monster_abnormal_gain: u32,
    /// 命中风暴·阈值 (v16, 仅 S1 命中通道): 风暴统计窗内纯命中事件 (受伤类
    /// 受击/出血/DOT 全部排除) 超过此数 → 进入风暴, 只保留 storm_keep_pct%
    /// 的命中震动 (抽样丢弃, 不记账不补发), 停手超过 storm_pause_ms 即恢复
    /// 刀刀震动。默认 10 条 (用户明确要求开启, 规范 §9.3 例外)。
    /// **0 = 关闭风暴抽样 (回到旧行为)**
    #[serde(default = "default_vib_storm_thr")]
    pub storm_thr: u32,
    /// 命中风暴·保留比例 % (风暴期每 N 条命中保留 1 条, N = 100÷此值; 50=两条震一条)
    #[serde(default = "default_vib_storm_keep")]
    pub storm_keep_pct: u32,
    /// 命中风暴·统计窗口 ms (窗内纯命中事件计数, 达阈值即入风暴)
    #[serde(default = "default_vib_storm_win")]
    pub storm_win_ms: u32,
    /// 命中风暴·恢复暂停 ms (距上一条纯命中事件超过此时长 → 立即恢复刀刀震动)
    #[serde(default = "default_vib_storm_pause")]
    pub storm_pause_ms: u32,
    /// 命中风暴·风暴期间暂时静音怪物异常反馈 (v16.6, 仅 S1): 勾选后风暴期间
    /// 0x04 怪物出血/中毒跳字不再震动 (零痕迹: 不打锚/不计密度/不进记账),
    /// 风暴结束或停手超过 storm_pause_ms 自动恢复。**默认 false = 旧行为**
    #[serde(default)]
    pub storm_mute_abnormal: bool,
    /// 命中风暴·风暴期间暂时静音评分点系统 (v16.7, 仅 S1): 勾选后风暴期间
    /// 评分族事件 (评分等级脉冲/评分点/闪避/暴击/破招/背击/最终击杀/凌空追击/
    /// 第一击/增益叠加/释放技能/镜头震动/技能震动/暴击特写/怪物死亡) 零痕迹
    /// 静音; 移动持续震动不属于评分点系统, 不受影响。恢复同上。
    /// **默认 false = 旧行为**
    #[serde(default)]
    pub storm_mute_rank: bool,
    /* ── ★高级算法总开关 (v16.8, 用户定稿: 每个高级算法大选项一个开关) ──
     * 语义: false = 该算法回到旧行为 (等效于把其参数按 0/关 语义覆盖),
     * 滑块值保留不动 (重新勾选即恢复)。全部默认 true = 现行行为。
     * 风暴检测 (storm_active) 与抽样开关解耦: 抽样关掉时仍持续检测,
     * 供两个"风暴期静音"开关使用 (修 v16.6/16.7 静音被阈值 0 掐死的 BUG)。 */
    /// 一刀多怪合并 (命中聚合窗 + 聚合记账) 总开关
    #[serde(default = "default_vib_true")]
    pub merge_enabled: bool,
    /// 命中限频 总开关
    #[serde(default = "default_vib_true")]
    pub hitcap_enabled: bool,
    /// 命中风暴抽样 总开关 (关 = 不抽样, 但风暴检测继续为静音开关服务)
    #[serde(default = "default_vib_true")]
    pub storm_enabled: bool,
    /// 持续降温 总开关
    #[serde(default = "default_vib_true")]
    pub sustain_enabled: bool,
    /// 脉冲落地 总开关
    #[serde(default = "default_vib_true")]
    pub tail_land_enabled: bool,
    /// 连击密度自适应 总开关
    #[serde(default = "default_vib_true")]
    pub density_enabled: bool,
    /// 命中自适应 (打太快自动减轻) 总开关
    #[serde(default = "default_vib_true")]
    pub adapt_enabled: bool,
    /// 走位能量积累 (移动积累增强) 总开关
    #[serde(default = "default_vib_true")]
    pub move_charge_enabled: bool,
    /// 各类事件衰减时长 自定义开关 (false = 用内置默认衰减时长, 滑块不生效)
    #[serde(default = "default_vib_true")]
    pub decay_enabled: bool,
    /// 算法窗口时长 (持续/节奏/爆发/连击统计) 自定义开关 (false = 用内置默认窗口)
    #[serde(default = "default_vib_true")]
    pub algo_windows_enabled: bool,
    /// 静默/反击/脉冲 开关 (false = 不再静默/不再反击加成/不再发脉冲; 测试强度保留)
    #[serde(default = "default_vib_true")]
    pub pulse_enabled: bool,
    /// ★统合衰减期 (v17, 仅 S1 风暴期, 默认关): 风暴期普通命中通道改用一条"统合
    /// 包络" —— 每次命中把旧包络瞬间清零后重新起振, 衰减时间统一固定, 到点硬归零。
    /// 连续命中 = 一击接一击的干净持续震动 (旧尾巴不再叠糊)。开启时风暴抽样与
    /// 命中限频/聚合记账对该通道让路 (每一击都重新起振)。
    #[serde(default)]
    pub storm_unified_enabled: bool,
    /// 统合衰减期时长 ms (固定衰减周期, 40-400)
    #[serde(default = "default_vib_storm_unified_ms")]
    pub storm_unified_ms: u32,
    /// ★S1 输出引擎模式 (v20, 仅 S1/ACT 路线; S4 路线不读此字段, 红线):
    /// 0 = 经典 ACT1 管线 (默认, 逐字节不变: 前置抬底 + 15% 只杀真零);
    /// 1 = S4 纯输出整形 (迟滞死区 + 重映射在后; 低于死区的轻反馈会被吞掉);
    /// 2 = S4+不丢震动 (S4 整形 + 低于死区的能量后置携带, 攒厚再出, 不丢击)。
    /// 模式 1/2 下 S4 的死区%/重映射下限% 旋钮对 S1 解锁可调。
    #[serde(default)]
    pub legacy_output_mode: u32,
    /// Attack frequency gain -196
    #[serde(default = "default_vib_40")]
    pub attack_gain: u32,
    /// Hit damage gain -196
    #[serde(default = "default_vib_60")]
    pub damage_gain: u32,
    /// Camera shake gain -196
    #[serde(default = "default_vib_80")]
    pub shake_gain: u32,
    /// Movement gain -196
    #[serde(default = "default_vib_20")]
    pub move_gain: u32,
    /// Total strength cap -196
    #[serde(default = "default_vib_100")]
    pub max_strength: u32,
    /// Decay time constant ms
    #[serde(default = "default_vib_180")]
    pub decay_ms: u32,
    /// Combo reset boost -196
    #[serde(default = "default_vib_15")]
    pub hit_boost: u32,
    /// Battle start pulse -196
    #[serde(default = "default_vib_35")]
    pub start_pulse: u32,
    /// Kill pulse -196
    #[serde(default = "default_vib_50")]
    pub kill_pulse: u32,
    /// Global master gain -196 (scales all output)
    #[serde(default = "default_vib_100")]
    pub master_gain: u32,
    /// Damage font hit strength -196
    #[serde(default = "default_vib_30")]
    pub font_strength: u32,
    /// Damage font minimum interval ms
    #[serde(default = "default_vib_40")]
    pub font_interval: u32,
    /// Right motor rhythm ratio -196 (50 = balanced)
    #[serde(default = "default_vib_50")]
    pub rhythm: u32,
    /// Font type strengths (default 0 = off, user enables one by one)
    #[serde(default)]
    pub font_hp: u32,
    #[serde(default)]
    pub font_special: u32,
    #[serde(default)]
    pub font_state: u32,
    #[serde(default)]
    pub font_effect: u32,
    #[serde(default)]
    pub font_attack: u32,
    #[serde(default)]
    pub font_hit: u32,
    /// Advanced params 19-29 (L/R ratios, decays, windows, combo/adaptive, pulses)
    #[serde(default = "default_vib_advanced", with = "vib_arr41")]
    pub advanced: [u32; 41],
}

pub fn default_vib_advanced() -> [u32; 41] {
    [100, 100, 0, 0, 380, 50, 10, 55, 30, 60, 50, 85, 25, 70, 70, 50, 45, 60, 30, 70, 70, 150, 90, 380, 35, 8, 40, 30, 4, 100, 30, 60, 20, 200, 50, 0, 150, 90, 90, 30, 100, ]
}

/// serde helpers for 26-element array
pub mod vib_arr26 {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(arr: &[u32; 26], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(arr.iter())
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u32; 26], D::Error> {
        let v: Vec<u32> = Vec::deserialize(d)?;
        let mut a = [0u32; 26];
        for (i, x) in v.iter().enumerate().take(26) {
            a[i] = *x;
        }
        Ok(a)
    }
}

/// serde helpers for 30-element array (rank L/R)
pub mod vib_arr30 {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(arr: &[u32; 30], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(arr.iter())
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u32; 30], D::Error> {
        let v: Vec<u32> = Vec::deserialize(d)?;
        let mut a = [0u32; 30];
        for (i, x) in v.iter().enumerate().take(30) {
            a[i] = *x;
        }
        Ok(a)
    }
}

pub fn default_vib_rank_lr() -> [u32; 30] {
    [0; 30]
}

/// serde helpers for 15-element array (rank gains)
pub mod vib_arr15 {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(arr: &[u32; 15], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(arr.iter())
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u32; 15], D::Error> {
        let v: Vec<u32> = Vec::deserialize(d)?;
        let mut a = [0u32; 15];
        for (i, x) in v.iter().enumerate().take(15) {
            a[i] = *x;
        }
        Ok(a)
    }
}

pub fn default_vib_rank_gain() -> [u32; 15] {
    /* ★R2.23: 4 个永久屏蔽事件默认强度 0 (破招/背击/镜头震动/技能震动)。
     * 这些事件 UI 无滑块、默认不该震; 设 0 与引擎入口屏蔽形成双保险。
     * idx: 3=破招 4=背击 10=镜头震动 12=技能震动 */
    let mut g = [100u32; 15];
    g[3] = 0;
    g[4] = 0;
    g[10] = 0;
    g[12] = 0;
    g
}

pub fn default_vib_rank_dur() -> u32 {
    300
}

pub fn default_vib_item_lr() -> [u32; 26] {
    [
        0, 0,  /* 0 总闸 L/R (0=保持原样) */
        0, 0,  /* 1 攻击频率 */
        0, 0,  /* 2 强度上限 */
        0, 0,  /* 3 衰减 */
        0, 0,  /* 4 连击 */
        0, 0,  /* 5 节奏 */
        0, 0,  /* 6 通用飘字 */
        0, 0,  /* 7 DOT */
        0, 0,  /* 8 特效 */
        0, 0,  /* 9 状态 */
        0, 0,  /* 10 特殊 */
        0, 0,  /* 11 命中 */
        0, 0,  /* 12 受击 */
    ]
}

impl Default for VibrationConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            advanced_enabled: false,
            motor_l_gain: 100,
            motor_r_gain: 100,
            random_gain: 0,
            out_smooth: 55,
            independent_test: false,
            move_independent: true,
            abs_freq_enabled: false,
            abs_freq_window_ms: 3000,
            abs_freq_max: 6,
            rank_decay_enabled: false,
            out_threshold: 28,
            remap_enabled: true,
            remap_min: 28,
            split_enabled: true,
            split_thr: 40,
            rank_decay_delay_ms: 2000,
            rank_decay_speed: 2,
            rank_decay_min_mul: 60,
            rank_decay_max_mul: 120,
            throttle_window_ms: 0,
            throttle_max_hits: 0,
            throttle_dense_ratio: 100,
            merge_keep: default_vib_merge_keep(),
            merge_cap: default_vib_merge_cap(),
            merge_hold: default_vib_merge_hold(),
            hitcap_max: default_vib_hitcap_max(),
            hitcap_win_ms: default_vib_hitcap_win(),
            hitmerge_ms: default_vib_hitmerge(),
            sustain_secs: default_vib_sustain_secs(),
            sustain_reduce: default_vib_sustain_reduce(),
            tail_land_pct: default_vib_tail_land(),
            monster_abnormal_gain: default_vib_monster_abnormal(),
            storm_thr: default_vib_storm_thr(),
            storm_keep_pct: default_vib_storm_keep(),
            storm_win_ms: default_vib_storm_win(),
            storm_pause_ms: default_vib_storm_pause(),
            storm_mute_abnormal: false,
            storm_mute_rank: false,
            merge_enabled: true,
            hitcap_enabled: true,
            storm_enabled: true,
            sustain_enabled: true,
            tail_land_enabled: true,
            density_enabled: true,
            adapt_enabled: true,
            move_charge_enabled: true,
            decay_enabled: true,
            algo_windows_enabled: true,
            pulse_enabled: true,
            storm_unified_enabled: false,
            storm_unified_ms: default_vib_storm_unified_ms(),
            legacy_output_mode: 0,
            item_lr: default_vib_item_lr(),
            rank_lr: default_vib_rank_lr(),
            rank_type_gain: default_vib_rank_gain(),
            rank_level_gain: 100,
            rank_duration: default_vib_rank_dur(),
            attack_gain: 0,
            damage_gain: 0,
            shake_gain: 0,
            move_gain: 0,
            max_strength: 0,
            decay_ms: 0,
            hit_boost: 0,
            start_pulse: 0,
            kill_pulse: 0,
            master_gain: 0,
            font_strength: 0,
            font_interval: 0,
            rhythm: 50,
            font_hp: 0,
            font_special: 0,
            font_state: 0,
            font_effect: 0,
            font_attack: 0,
            font_hit: 0,
            advanced: default_vib_advanced(),
        }
    }
}

fn default_vib_true() -> bool { true }
fn default_vib_40() -> u32 { 40 }
fn default_vib_60() -> u32 { 60 }
fn default_vib_80() -> u32 { 80 }
fn default_vib_20() -> u32 { 20 }
fn default_vib_100() -> u32 { 100 }

/* 群怪聚合 (v14.1) 默认参数: 开启 (keep 80 / cap 100 / 补发 80ms)。
 * keep=0 即关闭 —— 玩家可在震动页「群怪聚合」滑块组自由调控 */
fn default_vib_merge_keep() -> u32 { 80 }
fn default_vib_merge_cap() -> u32 { 100 }
fn default_vib_merge_hold() -> u32 { 80 }

/* 命中限频 (v14.2) 默认参数: 1 秒内命中脉冲最多 6 次 (0=关闭)。
 * 单挑普攻 2-4 次/秒永不触发, 群怪洪流封顶 6 脉冲/秒;
 * 超额命中全额记账进聚合能量, 每一击都不丢。 */
fn default_vib_hitcap_max() -> u32 { 6 }
fn default_vib_hitcap_win() -> u32 { 1000 }
/* 命中聚合窗 (v15.2) 默认 60ms: 群怪一刀的多条命中事件窗内合并, 一刀一震 */
fn default_vib_hitmerge() -> u32 { 60 }

/* 持续压制 (v15.3) 默认: 命中限频持续咬合 3 秒后, 命中震动再降 30%
 * (狂战士血之狂暴等持续性双倍打击的自动降温; 0 秒 = 关闭) */
fn default_vib_sustain_secs() -> u32 { 3 }
fn default_vib_sustain_reduce() -> u32 { 30 }

/* 脉冲落地 (v15) 默认 25%: 高负载期尾巴降到峰值 25% 即归零 (0=关闭) */
fn default_vib_tail_land() -> u32 { 25 }
/* 怪物异常反馈 (v15) 默认 1%: 出血/中毒跳字压到最低档 (0=完全关闭;
 * 注意 S1 重映射 20% 抬底, 1 实感约 20% 满幅) */
fn default_vib_monster_abnormal() -> u32 { 1 }

/* 命中风暴抽样 (v16) 默认: 1 秒窗内纯命中事件 ≥10 条 → 只保留一半震动
 * (每两条震一条), 停手 400ms 即恢复刀刀震 (0 = 关闭)。
 * 狂战士血之狂暴双倍打击+群怪场景命中事件暴增专用; 用户明确要求默认开启
 * (规范 §9.3 例外), 单挑慢速攻击 (1 秒 10 条以下) 永不触发。 */
fn default_vib_storm_thr() -> u32 { 10 }
fn default_vib_storm_keep() -> u32 { 50 }
fn default_vib_storm_win() -> u32 { 1000 }
fn default_vib_storm_pause() -> u32 { 400 }
/* 统合衰减期 (v17) 默认 120ms: 风暴期固定衰减周期 (开关默认关) */
fn default_vib_storm_unified_ms() -> u32 { 120 }

/* ★ACT1 特供预设附加默认 (v16.8 用户定稿: 高级调校默认开启 + 两个风暴期静音;
 * ★v24.16 用户手调追加: 该预设的"群怪治理"标量 —— 这些不是 60 槽预设字段,
 * 必须在这里随预设一起落地, 否则只调 60 槽/评分族, 实测耐听度对不上)。
 * 纯函数 (便于测试); GUI 应用预设时调用并同步原子量。 */
pub fn act1_preset_extras(vib: &mut VibrationConfig) {
    vib.advanced_enabled = true;
    vib.storm_mute_abnormal = true;
    vib.storm_mute_rank = true;
    /* ★v24.16 用户手调 (2026-09-13 实机定稿) */
    vib.sustain_secs = 1; // 打群怪几秒后自动降温 (秒, 0=关闭): 3 → 1 秒
    vib.tail_land_pct = 60; // 震尾多快切断 % (0=自然衰减): 25 → 60
    vib.storm_unified_enabled = true; // 统合衰减期: 风暴期每一击重新起振
    vib.storm_unified_ms = 40; // 统合衰减期时长 ms (40-400): 120 → 40
    vib.monster_abnormal_gain = 3; // 怪物异常反馈 (0x04) 出血/中毒/感电跳字 %
    /* ★v24.17 用户要求"一刀多怪合并默认为开": 出厂默认本来就是 true
     * (default_vib_true), 但用户现场配置里被关过 —— 这里写死, 保证应用本预设后一定开。
     * 关掉它 = 命中聚合窗/合并记账/补发全部回到旧行为 (一刀多怪各震各的、更吵)。 */
    vib.merge_enabled = true;
                                   /* 两个"母开关": 上面两个滑块要生效必须开着。
                                    * 默认即 true, 这里显式写死以保证应用预设后 100% 生效。 */
    vib.sustain_enabled = true;
    vib.tail_land_enabled = true;
}

fn default_vib_55() -> u32 {
    55
}

fn default_vib_move_indep() -> bool {
    true
}

fn default_vib_abs_win() -> u32 {
    3000
}
fn default_vib_rank_decay() -> bool {
    false
}

fn default_vib_3() -> u32 {
    28
}

fn default_vib_28() -> u32 {
    28
}

fn default_vib_split_thr() -> u32 {
    40
}

fn default_vib_rank_decay_delay() -> u32 {
    2000
}

fn default_vib_rank_decay_speed() -> u32 {
    2
}

fn default_vib_rank_decay_min() -> u32 {
    60
}

fn default_vib_rank_decay_max() -> u32 {
    120
}

fn default_vib_abs_max() -> u32 {
    6
}
fn default_vib_180() -> u32 { 180 }
fn default_vib_15() -> u32 { 15 }
fn default_vib_35() -> u32 { 35 }
fn default_vib_50() -> u32 { 50 }
fn default_vib_30() -> u32 { 30 }

/// serde helpers for long fixed-size arrays (>32 not supported by serde derive)
pub mod vib_arr60 {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(arr: &[u32; 60], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(arr.iter())
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u32; 60], D::Error> {
        let v: Vec<u32> = Vec::deserialize(d)?;
        let mut a = [0u32; 60];
        for (i, x) in v.iter().enumerate().take(60) {
            a[i] = *x;
        }
        Ok(a)
    }
}

pub mod vib_arr41 {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(arr: &[u32; 41], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(arr.iter())
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u32; 41], D::Error> {
        let v: Vec<u32> = Vec::deserialize(d)?;
        let mut a = [0u32; 41];
        for (i, x) in v.iter().enumerate().take(41) {
            a[i] = *x;
        }
        Ok(a)
    }
}

/// Named vibration parameter preset.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct VibrationPreset {
    pub name: String,
    /// 60 params, same order as AppState.vibration_params:
    /// [attack,damage,shake,move,max,decay,boost,start,kill,
    ///  master,font_str,font_ivl, font_hp,font_special,font_state,
    ///  font_effect,font_attack,font_hit, rhythm]
    #[serde(with = "vib_arr60")]
    pub params: [u32; 60],
    /// 13 项 L/R 权重 (-100..+100, 0=保持原样): 0=总闸 1=攻击 2=上限 3=衰减
    /// 4=连击 5=节奏 6=通用 7=DOT 8=特效 9=状态 10=特殊 11=命中 12=受击
    #[serde(default = "default_vib_item_lr", with = "vib_arr26")]
    pub item_lr: [u32; 26],
    /// 15 项评分事件 L/R 权重 (-100..+100, 0=保持原样)
    #[serde(default = "default_vib_rank_lr", with = "vib_arr30")]
    pub rank_lr: [u32; 30],
    /// 15 项评分细分事件独立强度 % (rank_type_gain, 0=关闭)
    #[serde(default = "default_vib_rank_gain", with = "vib_arr15")]
    pub rank_type_gain: [u32; 15],
    /// 评分等级强度 % (rank_level_gain)
    #[serde(default = "default_vib_100")]
    pub rank_level_gain: u32,
    /// 评分事件满幅脉冲时长 ms (rank_duration)
    #[serde(default = "default_vib_rank_dur")]
    pub rank_duration: u32,
    /// 输出平滑 % (v22.3: 一阶低通抑制低频嗡嗡声, 0=无, 高=柔)
    #[serde(default = "default_vib_55")]
    pub out_smooth: u32,
    /// ★v18: 用户是否主动覆盖过该预设 (保存为同名)。false = 内置管理条目:
    /// 应用时用内置值, 且列表条目自愈回内置值 (调乱可一键回归); true = 用户版本优先
    #[serde(default)]
    pub user_modified: bool,
}

/// 将带符号权重 (-100..+100) 转为 u32 存储 (负数用补码)
const fn lr(w: i32) -> u32 {
    w as u32
}

pub fn default_vibration_presets() -> Vec<VibrationPreset> {
    vec![
        /* ── 默认: 均衡全能 (清爽脆快, 整体偏轻) ──
         * 设计: 上限 45 整体偏轻, 衰减 50ms 柔和不震手,
         * 命中 40/特殊 55 分层清晰但轻, 曲线 95 平缓不饱和,
         * 左右均衡偏右 (命中 L-10/R+10 微偏右) */
        VibrationPreset {
            name: "默认".to_string(),
            params: [100, 0, 0, 0, 55, 40, 30, 0, 0, 100, 0, 40, 20, 80, 35, 40, 25, 30, 50, 95, 95, 6, 25, 380, 35, 8, 40, 30, 4, 40, 500, 35, 1200, 55, 200, 25, 55, 25, 60, 1500, 150, 90, 250, 20, 600, 1500, 3000, 160, 60, 30, 60, 25, 200, 50, 0, 150, 90, 90, 30, 100],
            item_lr: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, lr(-10), 10, 0, 0],
            rank_lr: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, lr(-15), 10, 0, 0, 10, 0, 0, 0],
            rank_type_gain: [60, 100, 100, 100, 100, 100, 90, 70, 75, 70, 100, 30, 100, 100, 100],
            rank_level_gain: 100,
            rank_duration: 300,
            out_smooth: 55,
            user_modified: false,
        },
        /* ── ACT1 特供: 老方案管线 (IVL 20ms/曲线 100 线性) + 弱机搭配,
         * 按 XBOX360 65535 量纲分配 (docs/震动系统开发规范_v20):
         *   命中 0x01=36 主体; 技能/暴击 0x10=55 分层 (略高于命中, 特殊攻击自带
         *   200ms 静默窗防叠加爆震); 受击 0x02=40; 出血 0x04=3 极低 (独立通道
         *   monster_abnormal_gain, 见 act1_preset_extras); 评分族压低; 怪物死亡中等。
         *   全局限幅: master 90 × 上限 75 (弱机保护)。连击增强 0 = 不做连击递增
         *   (用户 2026-09-13 手调: 只要一击一击的干净反馈, 不要越打越强)。
         *   密度自适应启用 (thr 45/降 40); 槽 1/2/3/7/8 为引擎无引用死槽, 恒 0;
         *   p[39]=移动积累窗口。
         *   ★v15.2 马达 L/R 调校: 命中偏右清脆 / 受击偏左低吼 / 特殊偏右,
         *   出血走独立"怪物异常反馈"通道 (此表中性);
         *   评分族: 移动偏左 (走路低频感)。仅 S1 路线在预设列表中显示。
         *   ★v16.4 参数收敛 (狂战士实机日志剂量归因: 命中/特殊/受击为三个最响
         *   通道): 命中 70→65 / 特殊 60→55 / 受击 45→40。
         *   ★v24.16 用户手调 (2026-09-13, 实机调优定稿):
         *     连击增强 35→0 (不做连击递增) / 命中 0x01 65→36 (更克制);
         *     评分族: 评分点 20→25 / 释放技能 20→45 / 怪物死亡 45→40。
         *   其余"群怪治理"标量 (持续降温/震尾切断/统合衰减期/怪物异常反馈) 不是
         *   60 槽预设字段, 由 `act1_preset_extras` 在应用本预设时一并落地。
         *   ⚠ 职业 ACT 变体的基底是 `act1_base_params()` 的**定稿快照**, 不随本表调优
         *   联动 —— 改这里不会静默改掉 39 个职业预设 (见该函数注释)。
         *   ★2026-12-05: 试听强度槽 p[59] 50→100 (修「试听 1 秒只有一半」; p[59] 仅试听用)。 */
        VibrationPreset {
            name: "ACT1 特供".to_string(),
            params: [100, 0, 0, 0, 75, 65, 0, 0, 0, 90, 0, 20, 20, 55, 25, 10, 36, 40, 50, 100, 100, 8, 50, 380, 35, 8, 40, 30, 4, 45, 500, 40, 800, 55, 300, 25, 60, 45, 60, 1200, 150, 90, 600, 30, 800, 1200, 3000, 150, 60, 40, 60, 35, 200, 30, 200, 150, 40, 40, 30, 100],
            item_lr: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, lr(-5), lr(-5), 0, 0, 0, 0, 0, 15, lr(-10), 10, lr(15), lr(-10)],
            rank_lr: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, lr(-15), 10, 0, 0, 0, 0, 0, 0],
            rank_type_gain: [25, 20, 30, 30, 30, 20, 20, 20, 20, 45, 20, 40, 20, 20, 40],
            rank_level_gain: 30,
            rank_duration: 250,
            out_smooth: 35,
            user_modified: false,
        },
        /* ── 低频攻击职业: 泛用低频震动 (重击向, 默认下方第 2 位) ──
         * 设计: 低频攻击间隔大, 每次震动可重可持久 (无叠加问题),
         * 上限 70/衰减 60ms 长余韵, 命中 45/受击 50/特殊 95 重反馈,
         * 密度自适应弱 (thr60 仅防异常暴增), 自适应降幅低 (低频无叠加),
         * 曲线 105 干净只反馈强击, 输出平滑 40 保持干脆 */
        VibrationPreset {
            name: "低频攻击职业".to_string(),
            params: [100, 0, 0, 0, 70, 60, 40, 0, 0, 100, 0, 40, 40, 95, 50, 45, 45, 50, 50, 105, 105, 5, 20, 380, 40, 8, 45, 30, 4, 60, 500, 20, 1200, 75, 200, 40, 95, 40, 60, 60, 160, 90, 300, 20, 600, 1000, 3000, 180, 60, 30, 90, 15, 200, 50, 300, 180, 90, 90, 30, 100],
            item_lr: [0, 0, 0, 15, 0, 0, 20, 10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 20, lr(-20), 15, 30, lr(-15)],
            rank_lr: [0, 0, 0, 0, 20, lr(-10), 0, 0, 0, 0, 25, lr(-10), 0, 0, 0, 0, 0, 0, 10, 0, 0, 0, lr(-25), 5, 0, 0, 30, lr(-15), 20, 0],
            rank_type_gain: [65, 90, 100, 100, 100, 100, 90, 75, 70, 80, 100, 25, 100, 100, 100],
            rank_level_gain: 100,
            rank_duration: 400,
            out_smooth: 40,
            user_modified: false,
        },
        /* ── 高频攻击职业: 泛用高频震动 (轻快防震手, 默认下方第 3 位) ──
         * 设计: 高频连击密集防叠加震手, 上限 45/衰减 35ms 快收,
         * 命中 20/受击 25/特殊 80 轻反馈, 注入间隔 45ms 拉开,
         * 密度自适应强 (thr25 窗口降 50%), 连击倍率限 1.4,
         * 强自适应 (连击密降 35%), 走位积累增强 (10%/35%/1800ms),
         * 柔和曲线 85 细腻, 输出平滑 70 防嗡 */
        VibrationPreset {
            name: "高频攻击职业".to_string(),
            params: [100, 0, 0, 0, 45, 35, 30, 0, 0, 100, 0, 45, 25, 80, 35, 40, 20, 25, 50, 85, 85, 10, 35, 380, 40, 8, 45, 30, 4, 25, 500, 50, 1200, 45, 200, 15, 50, 15, 60, 60, 150, 90, 140, 25, 600, 2000, 3000, 140, 40, 30, 80, 35, 200, 50, 120, 150, 90, 90, 30, 100],
            item_lr: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, lr(-10), 10, 0, 0],
            rank_lr: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, lr(-15), 10, 0, 0, 10, 0, 0, 0],
            rank_type_gain: [55, 90, 90, 90, 90, 90, 90, 70, 75, 75, 90, 30, 90, 100, 90],
            rank_level_gain: 100,
            rank_duration: 250,
            out_smooth: 70,
            user_modified: false,
        },
        /* ── 高振幅: 重型打击感 (重击向) ──
         * 设计: 衰减 75ms 长余韵(沉重), 命中 85/特殊 100 拉满,
         * 曲线 180 强饱和, 上限 70; 左马达也吃重(受击 L30),
         * 整体风格"重砸", 与默认/节奏律动拉开明显差距 */
        VibrationPreset {
            name: "高振幅".to_string(),
            params: [100, 0, 0, 0, 70, 65, 55, 0, 0, 100, 0, 40, 45, 100, 55, 65, 60, 70, 50, 180, 180, 3, 15, 380, 40, 8, 40, 30, 4, 60, 500, 20, 1200, 75, 200, 40, 60, 30, 80, 1000, 200, 90, 300, 30, 600, 1500, 3000, 200, 90, 30, 60, 15, 200, 50, 0, 200, 90, 90, 30, 100],
            item_lr: [0, 0, 0, 15, 0, 0, 20, 10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 20, lr(-20), 15, 30, lr(-15)],
            rank_lr: [0, 0, 0, 0, 20, lr(-10), 0, 0, 0, 0, 25, lr(-10), 0, 0, 0, 0, 0, 0, 10, 0, 0, 0, lr(-25), 5, 0, 0, 30, lr(-15), 20, 0],
            rank_type_gain: [65, 90, 100, 100, 100, 100, 90, 75, 70, 80, 100, 25, 100, 100, 100],
            rank_level_gain: 100,
            rank_duration: 450,
            out_smooth: 35,
            user_modified: false,
        },
        /* ── 节奏律动: 技能节奏感 (极脆律动向) ──
         * 设计: 衰减 25ms 极致短脆(每段技能清脆一跳), 命中 70 中高但极短,
         * 特效节奏周期 80ms 密集律动; 左马达仅微衬底(L-25),
         * 风格"跳节奏", 与高振幅的长余韵形成两个极端 */
        VibrationPreset {
            name: "节奏律动".to_string(),
            params: [100, 0, 0, 0, 70, 30, 35, 0, 0, 100, 0, 45, 35, 95, 35, 70, 55, 45, 55, 100, 100, 8, 30, 360, 30, 8, 35, 30, 4, 30, 500, 40, 1200, 50, 200, 20, 55, 20, 60, 1600, 160, 90, 250, 20, 700, 1500, 3000, 150, 50, 30, 70, 30, 200, 50, 0, 150, 90, 90, 30, 100],
            item_lr: [0, 0, 0, 15, 0, 0, lr(-10), 0, 0, 0, 0, 10, 0, 0, 0, 0, lr(-10), 15, 0, 0, 0, 15, lr(-15), 20, 0, 0],
            rank_lr: [0, 15, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 20, 0, 0, lr(-20), 5, 0, 0, 0, 30, 0, 0],
            rank_type_gain: [60, 90, 90, 90, 90, 90, 90, 75, 85, 80, 90, 30, 90, 100, 90],
            rank_level_gain: 100,
            rank_duration: 200,
            out_smooth: 55,
            user_modified: false,
        },
        /* ── 极简轻巧: 长时间刷图 (超轻省电向) ──
         * 设计: 命中 35/特殊 50 压到最轻, 衰减 30ms 瞬收,
         * 总闸 80 略降, 上限 45; 左马达大幅减弱(L-25~-30), 只留右马达轻反馈 */
        VibrationPreset {
            name: "极简轻巧".to_string(),
            params: [100, 0, 0, 0, 45, 30, 0, 0, 0, 80, 0, 60, 15, 60, 20, 35, 20, 20, 50, 100, 100, 2, 10, 400, 25, 6, 30, 30, 4, 25, 500, 45, 1200, 45, 200, 15, 55, 15, 45, 800, 90, 90, 250, 20, 600, 1500, 3000, 120, 30, 30, 60, 35, 200, 40, 0, 150, 90, 90, 30, 100],
            item_lr: [0, 0, lr(-15), lr(-5), 0, 0, lr(-15), lr(-5), 0, 0, 0, 0, 0, 0, lr(-15), lr(-5), 0, 0, lr(-15), 0, lr(-15), lr(-5), lr(-15), 0, lr(-15), 0],
            rank_lr: [0, 5, 0, 5, 0, 5, 0, 5, 0, 5, 0, 5, 0, 5, 0, 5, 0, 5, 0, 5, 0, 5, lr(-25), 0, 0, 5, 0, 5, 0, 5],
            rank_type_gain: [40, 50, 50, 50, 50, 50, 50, 45, 40, 45, 40, 20, 40, 50, 50],
            rank_level_gain: 60,
            rank_duration: 180,
            out_smooth: 70,
            user_modified: false,
        },
        /* ── 实战竞技: 高难本警示 (预警极端化) ──
         * 设计: 受击 90/状态 70/DOT 60 拉满生存预警(左重),
         * 命中 60 保持中等不吵; 静默 250ms 突显暴击, 反击 200%;
         * 与高振幅(纯重击)区分: 本预设重"生存感知"而非"打击感" */
        VibrationPreset {
            name: "实战竞技".to_string(),
            params: [100, 0, 0, 0, 65, 35, 60, 0, 0, 100, 0, 45, 55, 90, 70, 45, 40, 80, 55, 120, 120, 8, 30, 380, 35, 8, 40, 30, 4, 45, 500, 30, 1200, 60, 200, 30, 60, 30, 70, 1500, 180, 90, 250, 25, 800, 1500, 3000, 180, 70, 30, 60, 25, 200, 50, 250, 200, 90, 90, 30, 100],
            item_lr: [0, 0, 0, 5, 0, 0, 15, 0, 0, 0, 0, 0, 0, 0, 25, 10, 0, 0, 30, 10, 0, 20, lr(-10), 10, 30, 15],
            rank_lr: [0, 0, 30, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, lr(-20), 5, 0, 0, 20, 0, 30, 0],
            rank_type_gain: [60, 100, 90, 90, 90, 90, 85, 70, 80, 75, 90, 30, 90, 95, 100],
            rank_level_gain: 100,
            rank_duration: 380,
            out_smooth: 50,
            user_modified: false,
        },
        /* 测试版: 全部为 0, 玩家自行设计 */
        VibrationPreset {
            name: "测试版(全0)".to_string(),
            params: [0; 60],
            item_lr: [0; 26],
            rank_lr: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            rank_type_gain: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            rank_level_gain: 0,
            rank_duration: 0,
            out_smooth: 0,
            user_modified: false,
        },
    ]
}

/// 「ACT1 特供」预设管理 (纯函数, GUI 三处预设列表共用):
/// S1 路线 (legacy_client=true) 时保证其位于「默认」之下一位:
/// 缺失 → 从内置表拷贝插入; 已存在但错位 (旧版 push 到末尾的持久化残留)
/// → 搬移到「默认」之下; **内置管理条目 (user_modified=false) 的值自愈回内置表**
/// (版本升级换参数 / 用户调乱后, 应用即回到内置值)。
/// 返回是否发生变动, 供调用方按需落盘自愈。
/// 非 S1 路线不增不删 (由列表过滤器隐藏)。
pub fn ensure_act1_preset_position(
    presets: &mut Vec<VibrationPreset>,
    legacy_client: bool,
) -> bool {
    if !legacy_client {
        return false;
    }
    let target = |ps: &[VibrationPreset]| {
        ps.iter()
            .position(|x| x.name == "默认")
            .map(|i| i + 1)
            .unwrap_or(0)
    };
    match presets.iter().position(|x| x.name == "ACT1 特供") {
        None => {
            if let Some(pr) = default_vibration_presets()
                .into_iter()
                .find(|p| p.name == "ACT1 特供")
            {
                /* 插在「默认」之后 (用户要求: 默认下面), 无默认则置顶 */
                presets.insert(target(presets), pr);
                true
            } else {
                false
            }
        }
        Some(idx) => {
            let mut changed = false;
            /* ★v18: 内置管理条目 (未被用户"保存为同名"覆盖) 自愈回内置值 ——
             * 版本升级换了参数、或用户调乱后, 点应用即回到内置"保存的时候";
             * 用户主动覆盖过的条目 (user_modified=true) 保持不动 */
            if !presets[idx].user_modified {
                if let Some(b) = default_vibration_presets()
                    .into_iter()
                    .find(|p| p.name == "ACT1 特供")
                {
                    if presets[idx].params != b.params
                        || presets[idx].item_lr != b.item_lr
                        || presets[idx].rank_lr != b.rank_lr
                        || presets[idx].rank_type_gain != b.rank_type_gain
                        || presets[idx].rank_level_gain != b.rank_level_gain
                        || presets[idx].rank_duration != b.rank_duration
                        || presets[idx].out_smooth != b.out_smooth
                    {
                        presets[idx].params = b.params;
                        presets[idx].item_lr = b.item_lr;
                        presets[idx].rank_lr = b.rank_lr;
                        presets[idx].rank_type_gain = b.rank_type_gain;
                        presets[idx].rank_level_gain = b.rank_level_gain;
                        presets[idx].rank_duration = b.rank_duration;
                        presets[idx].out_smooth = b.out_smooth;
                        changed = true;
                    }
                }
            }
            let want = target(presets);
            if idx == want {
                return changed;
            }
            /* 先删后重算目标位 (remove 会使「默认」在其后的情形索引偏移) */
            let pr = presets.remove(idx);
            presets.insert(target(presets), pr);
            true
        }
    }
}

/// ★v19: ACT 专属预设命名判定 (仅 S1 路线显示): 「ACT1 特供」与所有「*-ACT」变体。
pub fn is_act_variant_name(name: &str) -> bool {
    name == "ACT1 特供" || name.ends_with("-ACT")
}

/// ★v19: 该名字是否有对应的内置 ACT 变体 (即 S1 下应被 "-ACT" 版替代的内置原版)。
/// 「ACT1 特供」「测试版(全0)」无变体, 不在此列。
pub fn is_act_base_name(name: &str) -> bool {
    name != "ACT1 特供"
        && name != "测试版(全0)"
        && default_vibration_presets().iter().any(|p| p.name == name)
}

/// ★v19: 预设下拉的可见条目 (真实下标, 名称)。
/// S1 路线: 隐藏有 ACT 变体的内置原版 (改用 "-ACT" 版), 保留 ACT1 特供/测试版/
/// 自建预设; S4 路线: 隐藏 ACT 专属 (ACT1 特供 + "*-ACT")。
/// 用真实下标回索引, 修"过滤后下标错位导致选错预设"的 BUG。
pub fn visible_preset_entries(
    presets: &[VibrationPreset],
    legacy: bool,
) -> Vec<(usize, String)> {
    presets
        .iter()
        .enumerate()
        .filter(|(_, p)| {
            if legacy {
                !is_act_base_name(&p.name)
            } else {
                !is_act_variant_name(&p.name)
            }
        })
        .map(|(i, p)| (i, p.name.clone()))
        .collect()
}

/// ★v19 ACT 力度档 (五档): 由职业/预设的重量定位决定上限与事件阶梯。
#[derive(Clone, Copy, PartialEq)]
pub enum ActTier {
    Light,
    Medium,
    Heavy,
    Extreme,
    Max,
}

/// ★v19 ACT 主反馈: 该职业/预设的主体事件 (其余事件落在其下)。
#[derive(Clone, Copy, PartialEq)]
pub enum ActSignature {
    Hit,
    Special,
    Taken,
    Dot,
}

/// 力度档查表: 职业原上限 (v21 五档 30/33/37/41/46) → ACT 力度档; 兼作 ACT 变体上限
/// (62/67/72/78, 见 `act_ladder`; 最重档 84 落 `_`) 的反查 —— 应用职业预设时马达语言按
/// `act_tier_from_max(变体.params[4])` 取档。★2026-12-05 之前变体 p[4] 全部落到 Max,
/// 39 个职业清一色用最重档的 L/R 权重 (分档马达语言从未生效)。
/// ★2026-12-05 舒适版: 变体上限改 62/67/72/78/84, 反查行同步更新; 84 仍落 `_ => Max`。
pub fn act_tier_from_max(orig_max: u32) -> ActTier {
    match orig_max {
        0..=30 => ActTier::Light,
        31..=33 => ActTier::Medium,
        34..=37 => ActTier::Heavy,
        38..=41 => ActTier::Extreme,
        62 => ActTier::Light,  /* ★2026-12-05 舒适版 ACT 变体上限反查 */
        67 => ActTier::Medium,
        72 => ActTier::Heavy,
        78 => ActTier::Extreme,
        _ => ActTier::Max,
    }
}

/// (上限, 命中, 特殊, 受击, DOT, 状态, 特效) —— ACT 事件力度阶梯 (职业与通用 -ACT 变体共用)。
/// ★2026-12-05 舒适版 (Xbox 360 手柄长期佩戴舒适性重定, 见 docs/ACT全职业特调表_v19.md):
///   五档命中 84→100、特殊全档 100、受击 64→80、DOT 8→12、状态 12→16, 档内上限 62→84;
///   频繁事件轻而短, 稀有事件才给重量且左右分担; 起始帧要越过 ERM 马达起动阈值。
/// ⚠ 职业 ACT 变体的基底是 `act1_base_params()` 的定稿快照, 不随「ACT1 特供」预设联动。
pub fn act_ladder(t: ActTier) -> (u32, u32, u32, u32, u32, u32, u32) {
    match t {
        ActTier::Light => (62, 84, 100, 64, 8, 12, 8),
        ActTier::Medium => (67, 88, 100, 68, 9, 13, 9),
        ActTier::Heavy => (72, 92, 100, 72, 10, 14, 10),
        ActTier::Extreme => (78, 96, 100, 76, 11, 15, 10),
        ActTier::Max => (84, 100, 100, 80, 12, 16, 11),
    }
}

/// 四类衰减 (命中/特殊/受击/状态) —— 轻快档更脆, 重击档更沉
/// ★2026-12-05 舒适版: 命中 26→34 / 特殊 48→72 / 受击 36→52 / 状态 22→26 (ms);
/// 整体略拉长以降低频繁事件的重复冲击, 状态衰减反而压短, 避免提示音拖尾。
pub fn act_decay(t: ActTier) -> (u32, u32, u32, u32) {
    match t {
        ActTier::Light => (26, 48, 36, 22),
        ActTier::Medium => (28, 54, 40, 23),
        ActTier::Heavy => (30, 60, 44, 24),
        ActTier::Extreme => (32, 66, 48, 25),
        ActTier::Max => (34, 72, 52, 26),
    }
}

/// ★2026-12-05 ACT 职业变体的输出平滑 % (一阶低通系数 k = 平滑%×0.9, 越大起振越快):
/// 轻档脆 (起振快), 重档沉 (略慢)。原先全档写死 35 —— 首帧只有目标的 31%, 轻重档手感糊在一起。
/// ★2026-12-05 舒适版: 66/64/62/60/58, 每档再快一点, 保证起始帧足够越过马达起动阈值。
pub fn act_out_smooth(t: ActTier) -> u32 {
    match t {
        ActTier::Light => 66,
        ActTier::Medium => 64,
        ActTier::Heavy => 62,
        ActTier::Extreme => 60,
        ActTier::Max => 58,
    }
}

/// ★v19.5 / ★v24.16: 职业 ACT 变体的 60 槽参数基底 (职业定稿快照)。
///
/// 设计原话: "基于 ACT1 特供预设, 再根据职业理念修改"。★v24.16 之前本函数直接取
/// 「ACT1 特供」预设的 `params`, 而 `act_build_params_from` 只重建事件/衰减/三闸/算法组,
/// **不改** p[5]/[6]/[10]/[18]/[19]/[20] 等槽位 —— 于是改一次「ACT1 特供」会静默改掉
/// 全部 39 个职业 ACT 变体 (例如 连击增强 p[6])。
/// 用户 2026-09-13 只要求调「ACT1 特供」这一个预设, 所以这里改为**定稿快照**:
/// 职业基底固定为 v19.5 定稿值, 不随预设调优联动 (39 个职业预设逐字节不变)。
/// ★2026-12-05: 试听强度槽 p[59] 50→100 (修「试听 1 秒只有一半」; p[59] 仅试听用)。
/// 若哪天真要让职业也跟动, 直接改本表即可 (不要改回"读预设")。
pub fn act1_base_params() -> [u32; 60] {
    [100, 0, 0, 0, 75, 65, 35, 0, 0, 90, 0, 20, 20, 55, 25, 10, 65, 40, 50, 100, 100, 8, 50, 380, 35, 8, 40, 30, 4, 45, 500, 40, 800, 55, 300, 25, 60, 45, 60, 1200, 150, 90, 600, 30, 800, 1200, 3000, 150, 60, 40, 60, 35, 200, 30, 200, 150, 40, 40, 30, 100]
}

/// ★v19.4 ACT 高级算法组重建 (职业与通用预设共用): 按源参数的"职业原型标记"
/// 重写密度自适应/连击倍率/命中自适应/移动/窗口/脉冲 —— 原型 = 高连击 / 重击 /
/// 通用 (由源阈值推断) × 走位 / 站桩 / 中性。曲线 (19/20) 保留源值 (饱和个性)。
///
/// ★2026-12-05 舒适版 (Xbox 360 手柄基准): 只改五个参数值 ——
///   p[40] DOT 保持/衰减窗口 150/200 → 90ms, 降低 DOT 跳字密集时的连续拖尾;
///   p[43] 爆发保底 30/40 → 0, 去掉爆发期右马达常驻底噪;
///   连击倍率上限 140/170/155 → 125/145/135, 连击加成封顶收窄;
///   p[56] 唤醒 40/80 → 40、p[57] 里程碑 40/80 → 40, 压低偶发提示的突兀峰值。
/// 其余阈值、分支和算法逻辑一律不动。
pub fn act_rebuild_advanced(p: &mut [u32; 60], src: &[u32; 60]) {
    /* 原型标记一律取自 src (职业/预设的原始画像), 值写入 p */
    let combo_heavy = src[29] <= 35 || src[47] <= 145;
    let heavy = src[29] >= 60 || src[47] >= 160;
    let mobile = src[21] >= 10;
    let static_ = src[21] <= 3;
    let src_reduce = src[31];
    let src_period = src[41];
    let src_burst = src[42];
    let src_counter = src[44];
    let src_silence = src[54];
    let src_counter_mul = src[55];
    let src_intr_pulse = src[58];

    /* 移动质感统一 (v22.1 全职业一致) + 走位能量积累按原型 */
    p[23] = 380;
    p[24] = 40;
    p[25] = 8;
    p[26] = 45;
    p[27] = 30;
    p[28] = 4;
    if mobile {
        p[21] = 12;
        p[22] = 40;
        p[39] = 1800;
    } else if static_ {
        p[21] = 2;
        p[22] = 10;
        p[39] = 1000;
    } else {
        p[21] = 6;
        p[22] = 25;
        p[39] = 1500;
    }

    /* 连击密度自适应 (v21 二·五·1 职业配置) */
    if combo_heavy {
        p[29] = 35;
        p[30] = 500;
        p[31] = 40;
        p[32] = 800;
        p[33] = 60;
        p[34] = 300;
    } else if heavy {
        p[29] = 65;
        p[30] = 500;
        p[31] = 20;
        p[32] = 1000;
        p[33] = 75;
        p[34] = 300;
    } else {
        p[29] = 45;
        p[30] = 500;
        p[31] = 32;
        p[32] = 1000;
        p[33] = 55;
        p[34] = 250;
    }

    /* 连击倍率/窗口/中断门槛 */
    if combo_heavy {
        p[45] = 2200;
        p[47] = 125;
        p[48] = 33;
        p[49] = 30;
    } else if heavy {
        p[45] = 1100;
        p[47] = 145;
        p[48] = 43;
        p[49] = 50;
    } else {
        p[45] = 1500;
        p[47] = 135;
        p[48] = 38;
        p[49] = 40;
    }

    /* 命中自适应 (连击密 → 大幅降强度防震手; 重击型弱自适应) */
    if src_reduce >= 40 {
        p[50] = 55;
        p[51] = 35;
        p[52] = 200;
        p[53] = 40;
    } else {
        p[50] = 65;
        p[51] = 20;
        p[52] = 250;
        p[53] = 50;
    }

    /* 窗口 (DOT/特效/爆发/反击/空闲; 连击窗已按原型) */
    p[40] = 90; /* ★2026-12-05 舒适版: DOT 保持/衰减压到 90ms */
    p[41] = if src_period <= 80 { 80 } else { 90 };
    p[42] = if src_burst <= 300 { 250 } else { 600 };
    p[43] = 0; /* ★2026-12-05 舒适版: 爆发保底关闭 */
    p[44] = if src_counter >= 800 { 1000 } else { 800 };
    p[46] = 3000;

    /* 静默/反击/脉冲 */
    p[54] = if src_silence >= 200 { 250 } else { 200 };
    p[55] = if src_counter_mul >= 150 { 150 } else { 130 };
    p[56] = 40; /* ★2026-12-05 舒适版: 唤醒统一 40 */
    p[57] = 40; /* ★2026-12-05 舒适版: 里程碑统一 40 */
    p[58] = if src_intr_pulse >= 40 { 40 } else { 30 };
}

/// ★v19.4 ACT 马达语言 (item_lr[26]): 命中偏右清脆 / 受击偏左低吼 / 特殊偏右 /
/// DOT/状态轻提示; 幅度随档位递增 (轻档右马达清脆点射, 重档左马达逐步吃重)。
/// ★2026-12-05 舒适版: 特殊改为左右分担 (重档 L 转正), 受击 L 更轻/R 更柔;
/// DOT 回落到 (-15,-15), 状态 (-12,-12), 减少持续底噪。
pub fn act_motor_item_lr(tier: ActTier) -> [u32; 26] {
    /* (命中 L/R, 特殊 L/R, 受击 L/R): 轻档 = 右马达清脆点射, 重档 = 左马达逐步吃重 */
    let (hit_l, hit_r, sp_l, sp_r, tk_l, tk_r): (i32, i32, i32, i32, i32, i32) = match tier {
        ActTier::Light => (-30, 10, 0, 5, 8, -15),
        ActTier::Medium => (-22, 14, 0, 8, 12, -16),
        ActTier::Heavy => (-16, 18, 2, 11, 16, -17),
        ActTier::Extreme => (-10, 21, 4, 14, 20, -18),
        ActTier::Max => (-5, 25, 6, 17, 24, -20),
    };
    let mut w = [0u32; 26];
    w[7 * 2] = lr(-15); /* DOT 微轻 */
    w[7 * 2 + 1] = lr(-15);
    w[9 * 2] = lr(-12); /* 状态 轻提示 */
    w[9 * 2 + 1] = lr(-12);
    w[10 * 2] = lr(sp_l); /* 特殊 */
    w[10 * 2 + 1] = lr(sp_r);
    w[11 * 2] = lr(hit_l); /* 命中偏右清脆 */
    w[11 * 2 + 1] = lr(hit_r);
    w[12 * 2] = lr(tk_l); /* 受击偏左低吼 */
    w[12 * 2 + 1] = lr(tk_r);
    w
}

/// ★2026-12-05 ACT 评分马达语言 (rank_lr[30]): 15 个评分事件 × (L, R) ——
/// 击杀/震屏偏左(低频重感), 暴击/闪避偏右(清脆), 移动偏左(不变)。
pub fn act_rank_lr() -> [i32; 30] {
    /* 15 个评分事件 × (L, R): 击杀/震屏偏左(低频重感), 暴击/闪避偏右(清脆), 移动偏左(不变) */
    [
        0, 5,    /* 0 评分点/等级 */
        -10, 10, /* 1 极限闪避 */
        5, 15,   /* 2 暴击 */
        0, 10,   /* 3 破招 */
        -5, 10,  /* 4 背击 */
        15, 5,   /* 5 最终击杀 */
        -5, 5,   /* 6 凌空追击 */
        10, 0,   /* 7 破甲 */
        -10, -5, /* 8 增益叠加 */
        5, 10,   /* 9 释放技能 */
        20, -5,  /* 10 镜头震动 */
        -15, 10, /* 11 移动 */
        5, 10,   /* 12 技能震动 */
        10, 15,  /* 13 暴击/击杀特写 */
        0, 0,    /* 14 怪物死亡 (引擎不走这对权重) */
    ]
}

/// ★v19 ACT 参数构造 (职业与通用预设共用): 按档位重建事件阶梯/衰减/三闸,
/// 主反馈显式指定, 飘字间隔 ≤20ms; 高级算法组按原型重写; 其余槽位保留源参数。
/// `max_override` 用于进一步压低个别预设的响度 (如极简轻巧)。
pub fn act_build_params(
    base: &[u32; 60],
    tier: ActTier,
    sig: ActSignature,
    max_override: Option<u32>,
) -> [u32; 60] {
    act_build_params_from(base, base, tier, sig, max_override)
}

/// ★v19.5 ACT 参数构造 (基底与画像分离): `base` = 参数基底 (职业用 ACT1 特供,
/// 通用预设用其自身), `src` = 原型画像来源 (档位/密度/连击/走位标记)。这样
/// "ACT1 特供概念最优先" 的槽位 (连击增强/曲线/节奏等) 全部取自基底, 而职业
/// 个性只影响原型相关组。
pub fn act_build_params_from(
    base: &[u32; 60],
    src: &[u32; 60],
    tier: ActTier,
    sig: ActSignature,
    max_override: Option<u32>,
) -> [u32; 60] {
    let (mut max, hit, special, taken, dot, state, effect) = act_ladder(tier);
    if let Some(m) = max_override {
        max = m;
    }
    let (dec_a, dec_s, dec_h, dec_st) = act_decay(tier);
    let (hit_v, sp_v, tk_v, dt_v) = match sig {
        ActSignature::Hit => (hit, special, taken, dot),
        ActSignature::Special => (hit.saturating_sub(4), special.max(hit), taken, dot),
        ActSignature::Taken => (hit.saturating_sub(4), special, taken.max(hit), dot),
        ActSignature::Dot => (hit.saturating_sub(4), special, taken, dot.max(hit)),
    };
    let mut p = *base;
    p[0] = 100;
    p[4] = max;
    p[9] = 90;
    p[11] = base[11].min(20);
    p[12] = dt_v;
    p[13] = sp_v;
    p[14] = state;
    p[15] = effect;
    p[16] = hit_v;
    p[17] = tk_v;
    p[35] = dec_a;
    p[36] = dec_s;
    p[37] = dec_h;
    p[38] = dec_st;
    /* ★v19.4/19.5 高级算法组重建: 标记取自 src, 值写入 p */
    act_rebuild_advanced(&mut p, src);
    p
}

/// ★v19 ACT 变体的评分族压低 (ACT1 特供口径: 细分强度 ×0.3, 等级 ≤30, 时长 ≤250)
pub fn act_variant_rank_gains(base: &[u32; 15]) -> [u32; 15] {
    let mut g = [0u32; 15];
    for i in 0..15 {
        g[i] = ((base[i] as f32) * 0.3).round().min(100.0) as u32;
    }
    g
}

/// ★v19 通用预设的 ACT 设计表 (按各自设计理念落到 ACT 框架内, 不求与 ACT1 相同):
/// 默认=中性基准 / 低频攻击=极重+特殊主体 / 高频攻击=轻盈 / 高振幅=最重 /
/// 节奏律动=轻脆+特殊主体 / 极简轻巧=最轻 (上限再压到 50) / 实战竞技=厚重+受击主体。
fn act_general_design(name: &str) -> (ActTier, ActSignature, Option<u32>) {
    use ActSignature::{Hit, Special, Taken};
    use ActTier::{Extreme, Heavy, Light, Max, Medium};
    match name {
        "默认" => (Medium, Hit, None),
        "低频攻击职业" => (Extreme, Special, None),
        "高频攻击职业" => (Light, Hit, None),
        "高振幅" => (Max, Hit, None),
        "节奏律动" => (Light, Special, None),
        "极简轻巧" => (Light, Hit, Some(50)),
        "实战竞技" => (Heavy, Taken, None),
        _ => (Medium, Hit, None),
    }
}

/// ★2026-12-05 通用预设 ACT 变体的 (曲线 L=R, 输出平滑) 覆盖表。
/// 曲线/平滑原先直接继承 S4 原表 —— S4 量纲下饱和曲线 (高振幅 180) 只影响收尾, 到了
/// ACT 线性量纲却把轻信号整体压扁: "最重档"高振幅-ACT 的命中峰值反而低于默认-ACT。
fn act_general_tune(name: &str) -> (u32, u32) {
    match name {
        "默认" => (100, 64),
        "低频攻击职业" => (100, 56),
        "高频攻击职业" => (95, 68),
        "高振幅" => (100, 56),
        "节奏律动" => (100, 66),
        "极简轻巧" => (110, 44),
        "实战竞技" => (100, 60),
        _ => (100, 60),
    }
}

/// ★v19: 通用预设的 ACT 变体表 (仅 S1 路线显示): 每个内置通用预设生成 "X-ACT"
/// (ACT1 特供本身 / 测试版(全0) 除外)。事件强度/衰减/三闸按各预设的设计理念
/// 落到 ACT 档位; 预设个性 (移动/密度/连击/窗口/马达权重) 原样保留,
/// 曲线/平滑按 `act_general_tune` 覆盖 (S4 饱和曲线不适用于 ACT 线性量纲)。
pub fn act_general_presets() -> Vec<VibrationPreset> {
    default_vibration_presets()
        .into_iter()
        .filter(|p| p.name != "ACT1 特供" && p.name != "测试版(全0)")
        .map(|p| {
            let (tier, sig, max_override) = act_general_design(&p.name);
            let (curve, smooth) = act_general_tune(&p.name);
            let mut params = act_build_params(&p.params, tier, sig, max_override);
            params[19] = curve;
            params[20] = curve;
            VibrationPreset {
                name: format!("{}-ACT", p.name),
                params,
                /* ★v19.4 马达 L/R 也换成 ACT 语言 */
                item_lr: act_motor_item_lr(tier),
                rank_lr: act_rank_lr().map(|v| v as u32),
                rank_type_gain: act_variant_rank_gains(&p.rank_type_gain),
                rank_level_gain: p.rank_level_gain.min(30),
                rank_duration: p.rank_duration.min(250),
                out_smooth: smooth,
                user_modified: false,
            }
        })
        .collect()
}

/// ★v19: 保证通用预设的 ACT 变体在列表中 (仅 S1)。缺失 → 插在其基准预设之后
/// (基准缺失则追加); 内置管理条目 (user_modified=false) 的值自愈回 ACT 变体表。
/// 返回是否发生变动 (调用方按需落盘)。
pub fn ensure_act_general_variants(
    presets: &mut Vec<VibrationPreset>,
    legacy_client: bool,
) -> bool {
    if !legacy_client {
        return false;
    }
    let mut changed = false;
    for want in act_general_presets() {
        match presets.iter().position(|x| x.name == want.name) {
            None => {
                let base = want.name.trim_end_matches("-ACT").to_string();
                let pos = presets
                    .iter()
                    .position(|x| x.name == base)
                    .map(|i| i + 1)
                    .unwrap_or(presets.len());
                presets.insert(pos, want);
                changed = true;
            }
            Some(idx) => {
                if !presets[idx].user_modified {
                    let same = presets[idx].params == want.params
                        && presets[idx].rank_type_gain == want.rank_type_gain
                        && presets[idx].rank_level_gain == want.rank_level_gain
                        && presets[idx].rank_duration == want.rank_duration
                        && presets[idx].item_lr == want.item_lr
                        && presets[idx].rank_lr == want.rank_lr
                        && presets[idx].out_smooth == want.out_smooth;
                    if !same {
                        presets[idx] = want;
                        changed = true;
                    }
                }
            }
        }
    }
    changed
}

/// ★v18 应用预设时的取值规则 (纯函数, 震动页「应用」与快捷卡/极简两条路径共用):
/// - 用户主动覆盖过的同名条目 (`user_modified=true`) 优先 —— 用户版本说了算;
/// - 否则内置同名预设优先 (内置 = "默认值": 版本升级换过参数、或用户调乱后,
///   点应用即回到内置"保存的时候", 不会被列表里的旧快照顶住);
/// - 用户列表有而内置没有 (自建预设) → 用用户条目;
/// - 两边都没有 → None (调用方忽略)。
pub fn pick_preset_for_apply(
    user_entry: Option<&VibrationPreset>,
    name: &str,
) -> Option<VibrationPreset> {
    let builtin = default_vibration_presets()
        .into_iter()
        .find(|p| p.name == name);
    match (user_entry, builtin) {
        (Some(u), _) if u.user_modified => Some(u.clone()),
        (_, Some(b)) => Some(b),
        (Some(u), None) => Some(u.clone()),
        (None, None) => None,
    }
}

/// Main application configuration structure.
/// ★v24.60 音频震动模式 (独立可选, 默认关)。
///
/// 语义: 监听系统/游戏声音 → 频带电平跟随融合引擎 (纯算法, 无 AI 模型) →
/// 驱动手柄马达。骨架取自 xbox-audio-rumble-studio (噪声底自适应门槛 + 内容
/// 三分类 + 攻/放/死区), 映射手感取自 audio-to-controller-vibration (频带分马达 +
/// 幂律压缩)。与 DLL 震动互不影响 (输出端 max 合并, 关闭态音频贡献恒 0)。
/// 字段全部带 serde default → 旧 Config.toml 无此节照常加载;
/// v24.59 及更早版本的旧字段 (sem_*/sep_*/gate_* 等) 会被 serde 安全忽略。
/// ★v24.61 一个自定义音频预设 (音频震动页「保存为」产物; 存进
/// `[audio_haptics.presets]`)。字段与引擎参数一一对应, 应用时逐项写回 config +
/// 原子量。内置预设不在列表里 (永远活在代码里, [`crate::audio_haptics::mapping::PRESETS`]);
/// 同名应用时**自定义优先** (对齐震动区 pick_preset_for_apply 语义)。
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AudioPresetConfig {
    pub name: String,
    /// true = 用户保存的自定义预设 (内置影子项用; 当前内置不进列表, 恒为 true)
    #[serde(default = "default_true")]
    pub user_modified: bool,
    #[serde(default = "default_ah_master")]
    pub master_gain_pct: u32,
    #[serde(default = "default_ah_low")]
    pub low_gain_pct: u32,
    #[serde(default = "default_ah_high")]
    pub high_gain_pct: u32,
    /// E 影音模式低频轨增益 % (0-200)。A-D 保留字段以兼容统一预设格式。
    #[serde(default = "default_ah_cinema_low")]
    pub cinema_low_gain_pct: u32,
    /// E 影音模式中频轨增益 % (0-200)。默认压低中频以减轻对白拥挤。
    #[serde(default = "default_ah_cinema_mid")]
    pub cinema_mid_gain_pct: u32,
    /// E 影音模式高频轨增益 % (0-200)。
    #[serde(default = "default_ah_cinema_high")]
    pub cinema_high_gain_pct: u32,
    #[serde(default = "default_ah_punch")]
    pub punch_pct: u32,
    #[serde(default = "default_ah_mask_threshold")]
    pub mask_threshold: u32,
    #[serde(default = "default_ah_adaptive")]
    pub adaptive_threshold: bool,
    #[serde(default = "default_ah_auto_profile")]
    pub auto_profile: bool,
    #[serde(default = "default_ah_music_mask")]
    pub music_mask_pct: u32,
    #[serde(default = "default_ah_quiet_mask")]
    pub quiet_mask: bool,
    #[serde(default = "default_ah_rhythm")]
    pub rhythm_pct: u32,
    #[serde(default = "default_ah_texture")]
    pub texture_pct: u32,
    #[serde(default = "default_ah_attack")]
    pub attack_pct: u32,
    #[serde(default = "default_ah_release")]
    pub release_pct: u32,
    #[serde(default = "default_ah_dead_zone")]
    pub dead_zone_pct: u32,
    #[serde(default = "default_ah_map_max")]
    pub map_max: u32,
    #[serde(default = "default_ah_dual_motor")]
    pub dual_motor: bool,
    #[serde(default = "default_ah_vocal_only")]
    pub vocal_only: bool,
    #[serde(default = "default_ah_bass_high")]
    pub bass_high_hz: u32,
    #[serde(default = "default_ah_vocal_low")]
    pub vocal_low_hz: u32,
    #[serde(default = "default_ah_vocal_high")]
    pub vocal_high_hz: u32,
    /// 模式增强设置随新版预设保存；schema 0 应用时保留当前增强设置。
    #[serde(default = "default_ah_smart_strength")]
    pub smart_strength_pct: u32,
    #[serde(default = "default_ah_smart_duration")]
    pub smart_duration_pct: u32,
    #[serde(default = "default_ah_c_upgrade")]
    pub c_upgrade_pct: u32,
    #[serde(default = "default_ah_c_sustain")]
    pub c_sustain_suppress_pct: u32,
    #[serde(default = "default_ah_c_bgm_filter")]
    pub c_bgm_filter: bool,
    #[serde(default)]
    pub d_profile_id: Option<String>,
    /// 0 = 旧原生参数；1 = 用户显式选择新版内置档。
    #[serde(default)]
    pub d_profile_revision: u8,
    /// 0 = 旧预设仅恢复通用参数；1 = 完整恢复增强参数与 D 身份。
    #[serde(default)]
    pub schema_version: u8,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AudioHapticsConfig {
    /// 总开关 (默认关 —— 不开就不参与任何运行)
    #[serde(default)]
    pub enabled: bool,
    /// 预设名 (mapping::PRESETS 之一; 引擎不读它, GUI 一键应用用)
    #[serde(default = "default_ah_preset")]
    pub preset: String,
    /// 全局总强度 % (0-150)
    #[serde(default = "default_ah_master")]
    pub master_gain_pct: u32,
    /// 低频量感 % (0-200; 左马达: 爆炸/重击/贝斯的"闷"劲)
    #[serde(default = "default_ah_low")]
    pub low_gain_pct: u32,
    /// 高频量感 % (0-200; 右马达: 枪声/打击的"脆"劲)
    #[serde(default = "default_ah_high")]
    pub high_gain_pct: u32,
    /// E 影音模式低频轨增益 % (0-200)。A-D 保留字段以兼容统一预设格式。
    #[serde(default = "default_ah_cinema_low")]
    pub cinema_low_gain_pct: u32,
    /// E 影音模式中频轨增益 % (0-200)。默认压低中频以减轻对白拥挤。
    #[serde(default = "default_ah_cinema_mid")]
    pub cinema_mid_gain_pct: u32,
    /// E 影音模式高频轨增益 % (0-200)。
    #[serde(default = "default_ah_cinema_high")]
    pub cinema_high_gain_pct: u32,
    /// 打击对比度 0-200 (幂律 gamma; 100=线性, <100 轻声也震, >100 只震重击)
    #[serde(default = "default_ah_punch")]
    pub punch_pct: u32,
    /// 屏蔽门槛 (int16 尺度 RMS 0-1200; 比这更小的声音不震)
    /// 量纲说明: 游戏人声/枪声约 2000-6000, 城市 BGM 约 500-2000, 安静夜晚 <200。
    #[serde(default = "default_ah_mask_threshold")]
    pub mask_threshold: u32,
    /// 自适应底噪: 门槛随背景噪声自动抬高 (threshold = max(滑条, 噪声底×1.55))
    #[serde(default = "default_ah_adaptive")]
    pub adaptive_threshold: bool,
    /// 智能识别: 自动判断 BGM/人声/安静段并按模式调整手感 (xbox6 auto_profile)
    #[serde(default = "default_ah_auto_profile")]
    pub auto_profile: bool,
    /// BGM 段压制 % (0-100): 识别为背景音乐时, 连续震动额外压制的比例
    #[serde(default = "default_ah_music_mask")]
    pub music_mask_pct: u32,
    /// 安静段静音 (false = 保留一半跟随)
    #[serde(default = "default_ah_quiet_mask")]
    pub quiet_mask: bool,
    /// 节奏力度 % (0-100): BGM 段跟鼓点震的强度
    #[serde(default = "default_ah_rhythm")]
    pub rhythm_pct: u32,
    /// 细腻麻感 % (0-100): 人声/细节段的微颤纹理强度
    #[serde(default = "default_ah_texture")]
    pub texture_pct: u32,
    /// 响应速度 5-90 (越大出手越快越跟手; xbox6 attack_rate×100)
    #[serde(default = "default_ah_attack")]
    pub attack_pct: u32,
    /// 余韵 2-60 (越大收尾越绵; xbox6 release_rate×100)
    #[serde(default = "default_ah_release")]
    pub release_pct: u32,
    /// 死区 0-20 (低于此百分比的输出归零, 消除马达"嗡嗡"底噪)
    #[serde(default = "default_ah_dead_zone")]
    pub dead_zone_pct: u32,
    /// 满量程 (int16 尺度 RMS 500-12000; 到这个响度算满格)
    #[serde(default = "default_ah_map_max")]
    pub map_max: u32,
    /// 双马达分频: 低频→左马达 / 高频→右马达 (false = 双马达同步)
    #[serde(default = "default_ah_dual_motor")]
    pub dual_motor: bool,
    /// 只跟人声频段 (双马达关闭时生效; 开了以后音乐/环境音基本不震)
    #[serde(default = "default_ah_vocal_only")]
    pub vocal_only: bool,
    /// 低频带上限 Hz (200-1000; 低于此频率算"低频"走左马达)
    #[serde(default = "default_ah_bass_high")]
    pub bass_high_hz: u32,
    /// 人声带下限 Hz (300-1500)
    #[serde(default = "default_ah_vocal_low")]
    pub vocal_low_hz: u32,
    /// 人声带上限 Hz (1500-8000)
    #[serde(default = "default_ah_vocal_high")]
    pub vocal_high_hz: u32,
    /// ★v24.61 自定义预设列表 (音频页「保存为」写入; 内置预设不在此列)
    #[serde(default)]
    pub presets: Vec<AudioPresetConfig>,
    /// ★v24.50.1 只听白名单进程 (默认 false = 全局听系统声音, 开箱即用;
    /// 开启后复用连发白名单语义 —— 测试/任何游戏场景建议保持关)
    /// ⚠ v24.51 起为**遗留别名**: 保留仅为兼容旧 Config.toml 与既有契约测试,
    /// 真实开关请用 whitelist_enabled。两者取或。
    #[serde(default)]
    pub whitelist_filter: bool,
    /// ★R2.16c 音频专属白名单总开关 (默认**开** = 只听白名单; 玩家可切"听整个电脑")
    /// 与连发白名单 `process_whitelist` 完全独立, 不读写、不修改连发语义。
    /// 名单为空时引擎自动不过滤 (fail-open), 所以默认开不会让新用户没声音。
    #[serde(default = "default_ah_whitelist_enabled")]
    pub whitelist_enabled: bool,
    /// ★v24.52 白名单条目来源: "macro" = 直接复用连发白名单 (默认, 玩家只维护一份);
    /// "custom" = 只用下面的 whitelist_processes。
    /// 旧版把音频白名单做成独立空列表 + fail-closed, 开关一开就永远"等待白名单游戏" ——
    /// 这是"开白名单就没震动、但连发正常"的根因, 故默认改为复用连发列表。
    #[serde(default = "default_ah_whitelist_source")]
    pub whitelist_source: String,
    /// 音频白名单条目 (source=custom 时生效): 进程名 (dnf.exe, 忽略大小写)
    /// 或完整路径 (含 \ 或 /)。**列表为空 = 不做过滤** (只记日志提示), 不再静默全拒。
    #[serde(default)]
    pub whitelist_processes: Vec<String>,
    /// "process" = 按 PID 精确环回 (Win10 2004+, 只读白名单进程的声音);
    /// "foreground" = 仅前台白名单门控 + 默认输出设备全量环回 (兼容旧系统)。
    #[serde(default = "default_ah_whitelist_mode")]
    pub whitelist_mode: String,
    /// process 模式是否连目标进程的子进程音频一起采集
    #[serde(default = "default_ah_whitelist_tree")]
    pub whitelist_include_tree: bool,
    /// ★R2.21 采集输出设备 endpoint id。空 = 系统当前默认输出设备 (默认, 老配置零感知);
    /// 非空 = 枚举全部活跃 Render 端点按 id 精确匹配 (音响/显示器 HDMI 等),
    /// 找不到或设备被禁用则回退默认设备并写日志。仅"全设备环回"路径生效, 进程环回不受影响。
    #[serde(default)]
    pub capture_device_id: String,
    /// ★R2.25 DFO 混合震动开关: DLL 战斗事件当门控, 音频信号塑形轻重/节奏。
    /// 关闭时两路按原逻辑取大值。E 影音暂时旁路事件门控，保留这里的开关。
    #[serde(default)]
    pub hybrid_enabled: bool,
    /// ★R2.25 DLL 震动接收强度 % (0..=100, 默认 0):
    /// 0 = 纯音频优先 (完全不吃 DLL 强度, DLL 只做触发门控);
    /// 100 = 纯 DLL 震动; 中间线性混合。仅 hybrid_enabled 下生效。
    #[serde(default)]
    pub dll_blend_pct: u32,
    /// ★R2.22 DFO智能震动「全局震动强度」% (0..=150, 默认 100):
    /// 对混合/合成后的最终输出帧整体缩放 (音频 + DLL 相加之后再乘)，默认 100 不变。
    #[serde(default = "default_ah_smart_output_gain")]
    pub smart_output_gain_pct: u32,
    /// ★AI 智能增强总开关 = A/B 模式 (false=A 经典 / true=B AI 智能)。
    /// 默认关 → 输出与旧版逐字节一致; 所有新字段 serde default, 旧 Config.toml 不改也能开。
    #[serde(default)]
    pub smart_enabled: bool,
    /// 智能增强强度 % (0..=100); 0 = 自动等同 A 模式, 一键无损对比/回退。
    #[serde(default = "default_ah_smart_strength")]
    pub smart_strength_pct: u32,
    /// 智能增强对"持续时间/收尾"的影响程度 % (0..=100)。
    #[serde(default = "default_ah_smart_duration")]
    pub smart_duration_pct: u32,
    /// 音频算法选择：a 经典、b 智能、c 事件、d Xbox、e 影音。
    /// 旧配置无键时由 smart_enabled 推导 A/B，显式非法字符串降级 B。
    #[serde(default)]
    pub audio_algorithm_mode: Option<String>,
    /// ★C 模式 事件层增强 % (0..=100): 0 = 整层旁路 (逐字节回 B, 无损回退旋钮),
    /// 100 = 完整 C 事件层。语义对齐 smart_strength_pct (B 相对 A 的混合比例)。
    #[serde(default = "default_ah_c_upgrade")]
    pub c_upgrade_pct: u32,
    /// ★C 模式 BGM 持续层抑制 % (0..=100): MUSIC_LOCK (高置信 BGM) 时对持续
    /// 分量的最大压制比例; 未锁定时不生效 (输出保持 B)。
    #[serde(default = "default_ah_c_sustain")]
    pub c_sustain_suppress_pct: u32,
    /// ★C 模式 BGM 筛选开关 (默认开): false = 只做事件增强, 不压背景。
    #[serde(default = "default_ah_c_bgm_filter")]
    pub c_bgm_filter: bool,
    /// 稳定 D 档位身份，与可编辑参数和显示名称无关。
    #[serde(default)]
    pub d_profile_id: Option<String>,
    #[serde(default)]
    pub d_profile_revision: u8,
    /// 只保存各模式手感；当前顶层参数始终是活跃模式的权威投影。
    #[serde(default)]
    pub mode_snapshots: AudioModeSnapshots,

    /// ★扳机震动 · 音频反馈混合模式总开关 (默认关, 旧配置零感知)。
    /// 开: 扳机按下期间把音频动态信号按权重搬到扳机马达, 让扳机跟游戏音量节奏震。
    #[serde(default)]
    pub trigger_audio_mix_enabled: bool,
    /// ★音频占扳机马达的比重 % (0..=100, 默认 0):
    /// 0 = 纯行程曲线 (fork 原样, 静态)；100 = 扳机按下后强度完全跟音频音量走 (动态)；
    /// 中间 = 行程信号*(1-w) + 音频信号*w。仅 trigger_audio_mix_enabled 下生效。
    #[serde(default)]
    pub trigger_audio_weight_pct: u32,
    /// ★按下瞬间屏蔽握把马达的音频震动 (默认关)：
    /// 开 = 扳机按下期间握把音频震动让位给扳机; 关 = 两路互不干扰。
    #[serde(default)]
    pub trigger_mute_grip_on_press: bool,
    /// 只跟模式走，不属于预设、手感快照或全局智能开关。旧配置默认全关。
    #[serde(default)]
    pub separation_test: audio_snapshot::SeparationTest,
}

impl Default for AudioHapticsConfig {
    fn default() -> Self {
        // ⚠ config 是叶子模块 (architecture_tests::config_stays_leaf), 不允许引用
        // audio_haptics —— 这里的默认值**硬编码**自内置预设第一档「清晰音效」
        // (★v24.61 Owner 实测最佳, 打游戏也优先推荐)。改动预设排序/数值时必须同步这里,
        // 一致性由 state::audio_state::tests::config_defaults_match_preset 保证。
        Self {
            enabled: false,
            preset: default_ah_preset(),
            master_gain_pct: 72,
            low_gain_pct: 100,
            high_gain_pct: 100,
            cinema_low_gain_pct: default_ah_cinema_low(),
            cinema_mid_gain_pct: default_ah_cinema_mid(),
            cinema_high_gain_pct: default_ah_cinema_high(),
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
            presets: Vec::new(),
            whitelist_filter: false,
            whitelist_enabled: default_ah_whitelist_enabled(),
            whitelist_source: default_ah_whitelist_source(),
            whitelist_processes: Vec::new(),
            whitelist_mode: default_ah_whitelist_mode(),
            whitelist_include_tree: default_ah_whitelist_tree(),
            capture_device_id: String::new(),
            hybrid_enabled: false,
            dll_blend_pct: 0,
            smart_output_gain_pct: 100,
            smart_enabled: false,
            smart_strength_pct: default_ah_smart_strength(),
            smart_duration_pct: default_ah_smart_duration(),
            audio_algorithm_mode: None,
            c_upgrade_pct: default_ah_c_upgrade(),
            c_sustain_suppress_pct: default_ah_c_sustain(),
            c_bgm_filter: default_ah_c_bgm_filter(),
            d_profile_id: None,
            d_profile_revision: 0,
            mode_snapshots: AudioModeSnapshots::default(),
            trigger_audio_mix_enabled: false,
            trigger_audio_weight_pct: 0,
            trigger_mute_grip_on_press: false,
            separation_test: Default::default(),
        }
    }
}

/* ═══════════════════════════════════════════════════════════════════════════
 * ★扳机震动 + 音频反馈混合模式 (独立模块移植自 baiz13166/DfoVibration-Xbox-Trigger)
 * ═══════════════════════════════════════════════════════════════════════════ */

mod trigger_curve;

pub use trigger_curve::TriggerCurvePoint;
pub(crate) use trigger_curve::TriggerCurve;

pub const TRIGGER_PRESET_SLOTS: usize = 5;

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct TriggerRumblePreset {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings: Option<TriggerRumbleConfig>,
}

/// Xbox LT / RT 各自独立的开关与响应曲线。
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct TriggerRumbleConfig {
    pub left: TriggerMotorConfig,
    pub right: TriggerMotorConfig,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TriggerRumbleMode {
    #[default]
    Hold,
    Pulse,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct TriggerMotorConfig {
    pub enabled: bool,
    pub min_strength: u32,
    #[serde(rename = "strength")]
    pub max_strength: u32,
    pub travel_start: u32,
    pub travel_end: u32,
    pub mode: TriggerRumbleMode,
    pub pulse_ms: u32,
    pub release_ms: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub curve_points: Option<[TriggerCurvePoint; 3]>,
}

impl Default for TriggerMotorConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            min_strength: 0,
            max_strength: 40,
            travel_start: 0,
            travel_end: 100,
            mode: TriggerRumbleMode::Hold,
            pulse_ms: 120,
            release_ms: 0,
            curve_points: None,
        }
    }
}

impl TriggerMotorConfig {
    pub(crate) fn points(self) -> [TriggerCurvePoint; 3] {
        if let Some(points) = self.curve_points {
            return points.map(TriggerCurvePoint::bounded);
        }
        let end = self.travel_end.min(100);
        let start = self.travel_start.min(end);
        let max = self.max_strength.min(100);
        let min = self.min_strength.min(max);
        [
            TriggerCurvePoint { travel_pct: f64::from(start), strength_pct: f64::from(min) },
            TriggerCurvePoint {
                travel_pct: f64::from(start + end) / 2.0,
                strength_pct: f64::from(min + max) / 2.0,
            },
            TriggerCurvePoint { travel_pct: f64::from(end), strength_pct: f64::from(max) },
        ]
    }

    pub(crate) fn has_feedback(self) -> bool {
        self.enabled && self.points().iter().any(|point| point.strength_pct > 0.0)
    }
}

/* ═══════════════════════════════════════════════════════════════════════════
 * ★力反馈扳机 (北通70 系列) —— 与"扳机震动"独立的一路配置
 * ═══════════════════════════════════════════════════════════════════════════ */

/// 力反馈扳机配置。
///
/// 启用条件 (三项同时满足才有输出):
///   1. [`enabled`] 总开关打开;
///   2. 系统识别到北通70 力反馈扳机 (VID 北通 + PID 在力反馈清单);
///   3. 扳机被按下 (原生模式按行程出力, 音频模式仅按下瞬间起震)。
///
/// 两种模式可同时开: 都开时按 [`audio_weight_pct`] 混合,
/// 0% = 纯原生行程力反馈, 100% = 纯音频驱动, 中间线性过渡。
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct ForceFeedbackTriggerConfig {
    /// 总开关 (默认关 —— 关掉后与旧版逐字节一致, 不影响 Xbox 扳机震动)
    pub enabled: bool,
    /// 原生模式 (默认开): 按扳机行程给力反馈扳机施加阻力/震动
    pub native_enabled: bool,
    /// 音频震动力反馈模式 (默认关): 读系统音频驱动扳机, 仅按下时触发
    pub audio_enabled: bool,
    /// 音频权重 % (0..=100, 默认 50): 0=纯原生 / 100=纯音频 / 中间混合
    /// 仅两种模式同时开启时参与混合; 单开一种时该值忽略。
    pub audio_weight_pct: u32,
    /// 左扳机最大力反馈强度 % (0..=100, 默认 60)
    pub left_strength_pct: u32,
    /// 右扳机最大力反馈强度 % (0..=100, 默认 60)
    pub right_strength_pct: u32,
}

impl Default for ForceFeedbackTriggerConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            native_enabled: true,
            audio_enabled: false,
            audio_weight_pct: 50,
            left_strength_pct: 60,
            right_strength_pct: 60,
        }
    }
}

fn default_ah_preset() -> String { "清晰音效".to_string() }
fn default_ah_whitelist_source() -> String { "macro".to_string() }
fn default_ah_whitelist_mode() -> String { "process".to_string() }

/// ★R2.16c 音频白名单默认**开启**（只听白名单）。
/// 名单为空时引擎 fail-open（不过滤），所以新用户开箱即有声音；
/// 老用户 Config.toml 里已写死 false 的不受影响（尊重既有选择）。
fn default_ah_whitelist_enabled() -> bool { true }
fn default_ah_whitelist_tree() -> bool { true }
fn default_ah_smart_output_gain() -> u32 { 100 }
fn default_ah_smart_strength() -> u32 { 70 }
fn default_ah_smart_duration() -> u32 { 70 }
/* ★C 模式默认值 (设计文档 §4.12: 升级强度 70 / 持续层抑制 90 / 筛选开) */
fn default_ah_c_upgrade() -> u32 { 70 }
fn default_ah_c_sustain() -> u32 { 90 }
fn default_ah_c_bgm_filter() -> bool { true }
/* serde default 函数与 Default::default() 同值 (旧 Config.toml 缺字段时逐项兜底) */
pub const DEFAULT_CINEMA_LOW_GAIN_PCT: u32 = 110;
pub const DEFAULT_CINEMA_MID_GAIN_PCT: u32 = 65;
pub const DEFAULT_CINEMA_HIGH_GAIN_PCT: u32 = 110;

fn default_ah_master() -> u32 { 72 }
fn default_ah_low() -> u32 { 100 }
fn default_ah_high() -> u32 { 100 }
fn default_ah_cinema_low() -> u32 { DEFAULT_CINEMA_LOW_GAIN_PCT }
fn default_ah_cinema_mid() -> u32 { DEFAULT_CINEMA_MID_GAIN_PCT }
fn default_ah_cinema_high() -> u32 { DEFAULT_CINEMA_HIGH_GAIN_PCT }
fn default_ah_punch() -> u32 { 123 }
fn default_ah_mask_threshold() -> u32 { 260 }
fn default_ah_adaptive() -> bool { true }
fn default_ah_auto_profile() -> bool { false }
fn default_ah_music_mask() -> u32 { 40 }
fn default_ah_quiet_mask() -> bool { true }
fn default_ah_rhythm() -> u32 { 0 }
fn default_ah_texture() -> u32 { 30 }
fn default_ah_attack() -> u32 { 38 }
fn default_ah_release() -> u32 { 12 }
fn default_ah_dead_zone() -> u32 { 5 }
fn default_ah_map_max() -> u32 { 4200 }
fn default_ah_dual_motor() -> bool { false }
fn default_ah_vocal_only() -> bool { true }
fn default_ah_bass_high() -> u32 { 520 }
fn default_ah_vocal_low() -> u32 { 650 }
fn default_ah_vocal_high() -> u32 { 3600 }

/// ★v24.55 检查更新配置。
///
/// 语义: 启动后按需向"更新清单源"取最新版本号与发行包地址, 有新版本只弹一个
/// 会自动淡出的小浮窗 (不阻断、不强制)。**下载与否、下哪个包全由用户决定**:
///   - basic = 基础引擎 (--no-default-features, 无音频震动, ~10MB)
///   - full  = 完全版 (内嵌音频模型, 含后续全部 MOD, ~49MB)
/// 全部字段带 serde default → 旧 Config.toml 无此节照常加载 (auto_check 默认开)。
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct UpdateConfig {
    /// 启动时自动检查 (默认开; 关掉后仍可从设置手动检查)
    #[serde(default = "default_uc_auto")]
    pub auto_check: bool,
    /// 自定义清单地址 (留空 = 用内置源列表: jsDelivr → raw → GitHub Releases API)。
    /// 想走自建镜像/CDN 时填这里 (支持自建 update.json 或 GitHub release API 响应体)。
    #[serde(default)]
    pub manifest_url: String,
    /// 用户已选择"忽略此版本"的版本号 (命中则不再打扰; 手动检查仍会显示)
    #[serde(default)]
    pub skipped_version: String,
    /// 下载保存目录 (留空 = exe 同级 updates\ 目录; 不可写时退回 %TEMP%)
    #[serde(default)]
    pub download_dir: String,
    /// 渠道偏好 ("full"/"basic") —— 仅用于对话框里的默认高亮, 不改变"两个都能下"
    #[serde(default = "default_uc_channel")]
    pub channel: String,
    /// 上次检查成功的时间戳 (Unix 秒; 4 小时内不重复自动检查)
    #[serde(default)]
    pub last_check_unix: i64,
}

fn default_uc_auto() -> bool { true }
fn default_uc_channel() -> String { "full".to_string() }

impl Default for UpdateConfig {
    fn default() -> Self {
        Self {
            auto_check: default_uc_auto(),
            manifest_url: String::new(),
            skipped_version: String::new(),
            download_dir: String::new(),
            channel: default_uc_channel(),
            last_check_unix: 0,
        }
    }
}

/// Main application configuration structure.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct AppConfig {    /// Display tray icon
    pub show_tray_icon: bool,
    /// Show notification messages
    pub show_notifications: bool,
    /// Keep window always on top
    #[serde(default)]
    pub always_on_top: bool,
    /// Use dark theme mode
    #[serde(default)]
    pub dark_mode: bool,
    /// Application language
    #[serde(default)]
    pub language: Language,
    /// 首次运行用户指引已阅读 (serde default false → 新装/旧配置首次都会看到一次)
    #[serde(default)]
    pub guide_seen: bool,
    /// 完整模式窗口矩形记忆 [x, y, w, h] (逻辑坐标)
    #[serde(default)]
    pub window_rect_normal: Option<[f32; 4]>,
    /// 极简模式窗口矩形记忆 [x, y, w, h] (逻辑坐标)
    #[serde(default)]
    pub window_rect_minimal: Option<[f32; 4]>,
    /// 启动时进入极简模式
    #[serde(default)]
    pub minimal_mode: bool,
    /// ★v20.4: 经典模式 (老宿主 820×600 三页签窗口) 窗口矩形记忆 [x, y, w, h]
    #[serde(default)]
    pub window_rect_classic: Option<[f32; 4]>,
    /// ★v20.4: 启动时进入经典模式 (★v24.18: **默认关**, 首次运行进完整界面; 见 default_classic_mode)。
    /// 与极简模式互斥, 后切换的模式生效; 用户切过就记住, 退出后下次仍进同一模式
    #[serde(default = "default_classic_mode")]
    pub classic_mode: bool,
    /// 极简模式震动预设来源 (false=通用 / true=全职业)
    #[serde(default)]
    pub minimal_vib_preset_job: bool,
    /// 是否为 DFO 玩家 (首次运行询问; false 时隐藏「通用震动」「全职业预设」入口,
    /// 可随时在设置中改回; serde default true = 老用户行为不变)
    #[serde(default = "default_dfo_player")]
    pub dfo_player: bool,
    /// ★R2.22 DFO智能震动模式 (仅 dfo_player=true 时有意义):
    /// 首次引导「您会进行专业的手柄参数调整吗?」选「否」时置 true —— 隐藏
    /// 「通用震动 / 全职业预设」两个专业页签, 改为「DFO智能震动」页签;
    /// 默认 false = 专业参数模式 (既有行为)。仅首次引导写入, 设置里不再提供切换。
    #[serde(default)]
    pub dfo_smart_mode: bool,
    /// 震动引擎路线: true = S1 ACT1 老方案 (配老版 DLL 的事件语义, 通道拆分/
    /// 合成式输出/量纲归一/重映射前置), false = S4+ 新方案 (默认, 现行引擎)。
    /// 仅 dfo_player=true 时有意义; 首启第三段弹窗询问, 设置里可随时切换。
    #[serde(default)]
    pub vib_legacy_client: bool,
    /// 首启「客户端版本」询问弹窗是否已展示过 (dfo_player=true 时只在首次弹)
    #[serde(default)]
    pub vib_edition_asked: bool,
    /// 暂停/恢复切换键名。★R2.17: 空串 = 不设置 (默认)。
    /// 曾经的默认值是 `DELETE` —— 它会被 LL 键盘钩子全局吞掉, 导致系统里
    /// Delete / Shift+Delete 全部失效 (资源管理器删不了文件)。现默认不占用任何键。
    #[serde(default)]
    pub switch_key: String,
    /// Key mapping configurations
    pub mappings: Vec<KeyMapping>,
    /// ★v24.31 通用宏库: 序列宏文本里用 `宏(名字)` 引用 (所有映射共用)
    #[serde(default)]
    pub universal_macros: Vec<UniversalMacro>,
    /// Input timeout in milliseconds
    #[serde(default = "default_input_timeout")]
    pub input_timeout: u64,
    /// Default key repeat interval in milliseconds
    #[serde(default = "default_interval")]
    pub interval: u64,
    /// Default key press duration in milliseconds
    #[serde(default = "default_event_duration")]
    pub event_duration: u64,
    /// ★v24.27 组合键内相邻两键的间隔 ms (模拟人类手速, 逐键顺序执行);
    /// 0 = 关闭 (整组同按, 旧行为)
    #[serde(default = "default_combo_key_gap_ms")]
    pub combo_key_gap_ms: u64,
    /// ★v24.49 独占成员键: 这些手柄按钮的单键映射**让位给组合键** ——
    /// 单独按住也不再触发自己的映射, 只参与组合 (如牺牲 LB 单键, 换 LB+X/Y/A/B)。
    ///
    /// 存**按钮名** (`LB` / `X` / `DPad_Up`), 不带设备前缀 —— 同一预设下有线/蓝牙
    /// 各一份配置时无需重复勾选。运行时只对"实际出现在某多键组合里"的按钮生效
    /// (勾了但没组合用 → 交集为空, 单键功能不白丢)。
    /// 空 = 旧行为 (成员键照常单独触发)。
    #[serde(default)]
    pub chord_exclusive_keys: Vec<String>,
    /// ★v24.50 音频震动模式 (独立可选, 默认关; 见 [`AudioHapticsConfig`])
    #[serde(default)]
    pub audio_haptics: AudioHapticsConfig,
    /// ★扳机震动 (Xbox LT/RT 独立曲线) 与五组预设
    #[serde(default)]
    pub trigger_rumble: TriggerRumbleConfig,
    #[serde(default)]
    pub trigger_rumble_presets: [TriggerRumblePreset; TRIGGER_PRESET_SLOTS],
    /// ★力反馈扳机 (北通70 系列, 原生行程 / 音频驱动两种模式)
    #[serde(default)]
    pub force_feedback_trigger: ForceFeedbackTriggerConfig,
    /// ★v24.55 检查更新 (默认开自动检查; 见 [`UpdateConfig`])
    #[serde(default)]
    pub update: UpdateConfig,
    /// ★R2.22 原生手柄震动 (PS5/NS), 见 [`NativeHapticsConfig`]
    #[serde(default)]
    pub native_haptics: NativeHapticsConfig,
    /// Worker thread count (0 for auto-detection)
    #[serde(default = "default_worker_count")]
    pub worker_count: usize,
    /// Process whitelist (empty means all processes)
    /// 条目两种形态 (★结构优化: 支持同名不同版本的 exe 分别登记):
    /// - 纯进程名 (如 `dnf.exe`): 匹配任意路径的同名进程;
    /// - 完整路径 (如 `E:\games\A\DFO.exe`): 只匹配该路径的进程。
    #[serde(default)]
    pub process_whitelist: Vec<String>,
    /// 是否启用进程白名单过滤 (false = 全部放行, 列表保留不删)
    #[serde(default = "default_whitelist_enabled")]
    pub whitelist_enabled: bool,
    /// ★v24.40 白名单匹配模式: true = 简易模式 (所有条目只按文件名比对, 旧版行为,
    /// 换目录/换盘不失效); false = 精细模式 (含路径分隔符的条目按完整路径精确匹配,
    /// 两个同名不同版本 exe 各归各)。
    #[serde(default)]
    pub whitelist_simple_mode: bool,
    /// HID device baselines for button detection
    #[serde(default)]
    pub hid_baselines: Vec<HidDeviceBaseline>,
    /// ★v22.1 第三方手柄按键校准表 —— 每设备"槽位 → 物理按键/轴"覆盖。
    ///
    /// 非标准描述符的手柄 (如 20BC:5159 的 Back 报成 usage 5、LT/RT 是模拟轴) 无法用
    /// 固定 usage 表识别; 由用户在「校对手柄键位」里按一次实体键后记住。
    /// 格式: `"<VID>:<PID>|<slot_id>|<B|A>|<usage>"`
    /// (B=按钮 usage 如 5; A=模拟轴 usage 如 50=Z / 53=Rz, 用于 LT/RT 扳机)。
    #[serde(default)]
    pub hid_slot_usages: Vec<String>,
    /// Raw Input capture mode strategy
    #[serde(default = "default_capture_mode")]
    pub rawinput_capture_mode: String,
    /// XInput capture mode strategy
    #[serde(default = "default_xinput_capture_mode")]
    pub xinput_capture_mode: String,
    /// Device API preferences (VID:PID -> API preference)
    /// 序列化时按键名排序 (HashMap 迭代顺序不定, 避免每次保存文件抖动)
    #[serde(
        default,
        serialize_with = "serialize_sorted_device_prefs"
    )]
    pub device_api_preferences: HashMap<String, DeviceApiPreference>,
    /// Saved presets (named mapping snapshots)
    #[serde(default)]
    pub presets: Vec<Preset>,
    /// Currently active preset name (empty = none)
    #[serde(default)]
    pub current_preset: String,
    /// Vibration settings (DFO battle events -> gamepad motors)
    /// 实际持久化在路线专属的震动设定文件 (S1 → Vibration-ACT.toml, S4+ → Vibration.toml)。
    /// ★v24.15: `skip` = **读写都不经此文件** —— 早于"独立震动文件"的老版本可能把
    /// `[vibration]` 段写进 Config.toml, 若能读进来, 在路线文件缺失时会变成该路线的参数
    /// (把旧路线的手感/调参带过界)。现在唯一来源就是路线文件。
    #[serde(skip)]
    pub vibration: VibrationConfig,
    /// Named vibration presets (built-in 3 + user defined)
    /// 同 `vibration`: 持久化在路线专属震动设定文件; ★v24.15 起不从 Config.toml 读。
    #[serde(skip)]
    pub vibration_presets: Vec<VibrationPreset>,
    /* ★v24.19b 手柄隐藏暂时下线 (2026-09-14 用户决策: 代码整体注释, 避免影响主功能)。
     * 旧配置文件里残留的 hidhide_* 字段/小节会被 serde 直接忽略, 无需迁移。 */
    // /// ★v24.19 手柄隐藏 (HidHide) —— 玩家开关意图。
    // /// 运行态由驱动是否在装、游戏路径能否定位决定 (见 `docs/frozen/hidhide.rs`)。
    // #[serde(default)]
    // pub hidhide_enabled: bool,
    // /// ★v24.19 开启隐藏前抓取的驱动全局状态快照 (active/inverse/whitelist)。
    // /// 存在这里是为**崩溃自愈**: 正常退出会恢复并清掉; 残留即说明上次没退干净,
    // /// 下次启动 `HidHideController::startup_recovery` 原样写回驱动。
    // #[serde(default, skip_serializing_if = "Option::is_none")]
    // pub hidhide_snapshot: Option<crate::hidhide::HidHideSnapshot>,
    // /// ★v24.19 白名单进程名 → 可执行文件完整路径的学习表。
    // /// HidHide 的进程匹配按完整路径 (忽略大小写) 判定, 而白名单存的是进程名;
    // /// 游戏运行时自动学习一次, 之后不启动游戏也能定位。
    // #[serde(default)]
    // pub hidhide_learned_paths: std::collections::BTreeMap<String, String>,
}

/// HID device baseline configuration for button state detection.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct HidDeviceBaseline {
    /// Device identifier (vendor_id, product_id, serial or handle)
    pub device_id: String,
    /// Baseline HID data (idle state with no buttons pressed)
    pub baseline_data: Vec<u8>,
}

/// Preset configuration storing a named snapshot of mappings.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct Preset {
    /// Preset display name
    pub name: String,
    /// Key mappings included in this preset
    #[serde(default)]
    pub mappings: Vec<KeyMapping>,
    /// ★v20.3: 切换到此预设的组合键 (如 "F6" / "CTRL+F6"; 空 = 不绑定)。
    /// 全局热键 (GetAsyncKeyState, 游戏内也可切); 保存时校验: 不得与其他预设
    /// 或「连发切换键」重复 (防冲突)。
    #[serde(default)]
    pub switch_key: String,
}

/// ★v24.31 通用宏 (名字 + 序列文本; 大小写不敏感引用)
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct UniversalMacro {
    pub name: String,
    pub text: String,
}

/// Key mapping configuration for trigger-target pairs.
/// ★R2.14: 补 Default derive (backend 契约/测试构造用; 纯属性添加, serde 不变)。
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
pub struct KeyMapping {
    /// Trigger key name
    pub trigger_key: String,
    /// Target keys to send (supports multiple keys for simultaneous press)
    /// Uses SmallVec with inline capacity of 4 to reduce heap allocations for common cases
    #[serde(default = "default_target_keys")]
    pub target_keys: SmallVec<[String; 4]>,
    /// Optional override for repeat interval
    #[serde(default)]
    pub interval: Option<u64>,
    /// Optional override for press duration
    #[serde(default)]
    pub event_duration: Option<u64>,
    /// Enable turbo mode (auto-repeat)
    #[serde(default = "default_turbo_enabled")]
    pub turbo_enabled: bool,
    /// Mouse move speed in pixels per move (only for mouse movement)
    #[serde(default = "default_move_speed")]
    pub move_speed: i32,
    /// Enable double-tap simulation on first press (e.g. DNF run)
    #[serde(default)]
    pub double_tap_enabled: bool,
    /// Gap between the two simulated taps in milliseconds
    #[serde(default = "default_double_tap_gap_ms")]
    pub double_tap_gap_ms: u64,
    /// ★v21.0 摇杆三区奔跑: 勾选后该映射改走"按住"语义 (连发失效) ——
    /// 轻推摇杆(过死区)=方向键按住(走), 推过重推阈值=自动补一次"松开→再按下"
    /// (游戏判定双击→奔跑)。仅对 XInput 摇杆方向映射有意义, 其他触发源勾选无效果。
    #[serde(default)]
    pub run_enabled: bool,
    /// 重推阈值 (轴值满量程 32768 的百分比, 50-95; 默认 80)
    #[serde(default = "default_run_threshold")]
    pub run_threshold: u8,
    /// ★v21.1 重推阈值再检测: 进入重推区时模拟完整双击序列
    /// (松开→敲→松开→再按住)。DNF 的双击判定不把"一直按住"算作敲击,
    /// 走路中只补一次"松开→按下"仍判定走路 (用户实测); 默认 true。
    #[serde(default = "default_run_recheck")]
    pub run_recheck: bool,
    /// ★v24.31 锁定 Lock: 按一下 = 持续按住注入键不松 (挂机/长按类技能),
    /// 再按一下 = 松开。可与连发叠加 (锁定期间连发持续循环);
    /// 与 简易奔跑/重推奔跑 互斥 (奔跑有自身的按住语义, 引擎侧压制)。
    #[serde(default)]
    pub lock_enabled: bool,
    /// ★v24.31 按键序列宏: 非空时整条映射按序列执行 (见 sequence.rs 语法说明)。
    /// 序列接管输出语义 —— 连发/锁定/双击/奔跑在本条上全部停用。
    #[serde(default)]
    pub sequence_text: String,
    /// ★v24.31 抬起映射: 触发键**抬起**时额外发送的这组键 (收招/取消/点按区分)。
    /// 空 = 不发送 (旧行为)。发送语义 = 完整 按下→时长→抬起 周期, 时长用本条映射的时长。
    #[serde(default = "default_target_keys")]
    pub release_targets: SmallVec<[String; 4]>,
    /// User note/remark for this mapping
    #[serde(default)]
    pub note: String,
}

fn default_move_speed() -> i32 {
    5
}

/// 双击间隔默认值 (pub(crate): state.rs 测试模块复用)
pub(crate) fn default_double_tap_gap_ms() -> u64 {
    50
}

/// 奔跑重推阈值默认值 (80% 满量程; pub(crate): 测试夹具复用)
pub(crate) fn default_run_threshold() -> u8 {
    80
}

/// 重推再检测默认值 (true: DNF 要求完整双击序列; 测试夹具复用)
pub(crate) fn default_run_recheck() -> bool {
    true
}

fn default_turbo_enabled() -> bool {
    true
}

fn default_target_keys() -> SmallVec<[String; 4]> {
    SmallVec::new()
}

impl KeyMapping {
    /// Gets the target keys slice
    pub fn get_target_keys(&self) -> &[String] {
        &self.target_keys
    }

    /// Adds a target key
    /// ★v21.7d: 先按 `+` 拆成独立按键, 再按规范顺序重排 (下+上+空格 → 上+下+空格)。
    /// ★v24.26: 重复键**保留** (用户需求 ↓+Z+Z = 序列依次按); 大小写规范化成大写
    /// (UP+up = 同一个键按两次)。追加语义仅「鼠标映射…」菜单用; 键盘捕获走
    /// `set_slot_targets` 整份替换 (v24.18)。
    pub fn add_target_key(&mut self, key: String) {
        if key.trim().is_empty() {
            return;
        }
        let mut parts: Vec<String> = self.target_keys.to_vec();
        parts.extend(crate::util::key_combo_parts(&key));
        self.target_keys = crate::util::normalize_combo_parts(&parts).into();
    }

    /// Removes a target key
    pub fn remove_target_key(&mut self, key: &str) {
        self.target_keys.retain(|k| k != key);
    }

    /// Clears all target keys
    pub fn clear_target_keys(&mut self) {
        self.target_keys.clear();
    }

    /// ★v24.31 添加抬起映射目标键 (与 add_target_key 同一套规范化)
    pub fn add_release_key(&mut self, key: String) {
        if key.trim().is_empty() {
            return;
        }
        let mut parts: Vec<String> = self.release_targets.to_vec();
        parts.extend(crate::util::key_combo_parts(&key));
        self.release_targets = crate::util::normalize_combo_parts(&parts).into();
    }

    /// ★v24.31 移除抬起映射目标键
    pub fn remove_release_key(&mut self, key: &str) {
        self.release_targets.retain(|k| k != key);
    }

    /// ★v24.31 清空抬起映射目标键 (恢复旧行为)
    pub fn clear_release_keys(&mut self) {
        self.release_targets.clear();
    }

    /// Gets target keys as display string (comma separated)
    pub fn target_keys_display(&self) -> String {
        if self.target_keys.is_empty() {
            String::new()
        } else {
            self.target_keys.join(", ")
        }
    }
}

fn default_input_timeout() -> u64 {
    5
}
fn default_interval() -> u64 {
    5
}
fn default_event_duration() -> u64 {
    5
}
fn default_combo_key_gap_ms() -> u64 {
    40
}
fn default_worker_count() -> usize {
    0 // 0 means auto-detect based on CPU cores
}
fn default_capture_mode() -> String {
    "MostSustained".to_string()
}
fn default_xinput_capture_mode() -> String {
    "MostSustained".to_string()
}

fn default_dfo_player() -> bool {
    true
}

/// ★v20.4: 经典模式默认开启 (用户定稿"经典界面为默认开启"; serde default 使旧配置也生效)
fn default_classic_mode() -> bool {
    /* ★v24.18 用户要求: 首次运行默认进**完整界面** (旧默认是经典模式, 新用户一上手就是 820x600
     * 小窗、入口少容易找不到东西)。老用户 Config.toml 已有 classic_mode 键, 不受影响。 */
    false
}

fn default_whitelist_enabled() -> bool {
    true
}

/// device_api_preferences 按键名排序序列化 (HashMap 迭代顺序不定)
fn serialize_sorted_device_prefs<S>(
    m: &HashMap<String, DeviceApiPreference>,
    s: S,
) -> Result<S::Ok, S::Error>
where
    S: serde::Serializer,
{
    use serde::Serialize;
    let sorted: std::collections::BTreeMap<&String, &DeviceApiPreference> =
        m.iter().collect();
    sorted.serialize(s)
}

/// 原生手柄震动配置 (PS5 DualSense / NS Pro / Steam)。
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct NativeHapticsConfig {
    /// 原生震动总开关 (默认开; 关闭后退化为只有 XInput 震动)
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// 保留旧版配置的写出格式。蓝牙已自动识别，不能让旧包中的 false 屏蔽它。
    #[serde(skip_deserializing, default = "default_true")]
    pub bluetooth: bool,
}

impl Default for NativeHapticsConfig {
    fn default() -> Self {
        Self { enabled: true, bluetooth: true }
    }
}

impl Default for AppConfig {
    /// Creates a default configuration with sensible defaults.
    fn default() -> Self {
        Self {
            show_tray_icon: true,
            show_notifications: true,
            always_on_top: false, // Default: not always on top for backward compatibility
            dark_mode: false,     // Default: light theme for backward compatibility
            language: Language::default(),
            guide_seen: false,
            window_rect_normal: None,
            window_rect_minimal: None,
            window_rect_classic: None,
            minimal_mode: false,
            classic_mode: default_classic_mode(),
            minimal_vib_preset_job: false,
            dfo_player: default_dfo_player(),
            dfo_smart_mode: false,
            vib_legacy_client: false,
            combo_key_gap_ms: 40,
            chord_exclusive_keys: Vec::new(),
            audio_haptics: AudioHapticsConfig::default(),
            trigger_rumble: TriggerRumbleConfig::default(),
            trigger_rumble_presets: Default::default(),
            force_feedback_trigger: ForceFeedbackTriggerConfig::default(),
            update: UpdateConfig::default(),
            native_haptics: NativeHapticsConfig::default(),
            vib_edition_asked: false,
            switch_key: String::new(),
            /* ★R2.19d: 首次启动 = 干净的「无」状态。旧版出厂自带 Q→Q 连发映射，
             * 新用户一开软件就在按 Q 时自动连发，与"默认无预设/无映射"相悖。
             * 已有 Config.toml 的用户不受影响（load_from_file 原样读取）。 */
            mappings: Vec::new(),
            universal_macros: Vec::new(),
            input_timeout: default_input_timeout(),
            interval: default_interval(),
            event_duration: default_event_duration(),
            worker_count: default_worker_count(),
            process_whitelist: vec![], // Empty means all processes enabled
            whitelist_enabled: default_whitelist_enabled(),
            whitelist_simple_mode: false,
            hid_baselines: Vec::new(),
            hid_slot_usages: Vec::new(),
            rawinput_capture_mode: default_capture_mode(),
            xinput_capture_mode: default_xinput_capture_mode(),
            device_api_preferences: HashMap::new(),
            /* 连发预设表同样从空开始；UI 的「(无)」选项与空表已完整支持。
             * 用户第一次点「保存预设」才创建条目，不再预置一个"默认"空预设。 */
            presets: Vec::new(),
            current_preset: String::new(),
            vibration: VibrationConfig::default(),
            vibration_presets: default_vibration_presets(),
            // hidhide_enabled: false,
            // hidhide_snapshot: None,
            // hidhide_learned_paths: std::collections::BTreeMap::new(),
        }
    }
}

/// 震动设定基文件名 (S4+ 现行新方案路线直接用它)。
pub const VIBRATION_FILE: &str = "Vibration.toml";
/// ★v24.14: S1 (ACT1) 路线的独立震动设定文件 —— 与 S4 的 `Vibration.toml` 完全隔离,
/// 实时参数与预设列表各存一份, 互不覆盖 (用户要求: 两条路线互不干预)。
pub const VIBRATION_FILE_ACT: &str = "Vibration-ACT.toml";

/// ★v24.15: 原子写 —— 先写同目录 `<名>.<pid>.<n>.tmp` 再 rename 覆盖。
///
/// 直接 `fs::write` 会先截断再写: 中途崩溃 / 断电 / 两个实例同时写同一个文件, 都会留下
/// 半截文件; 而半截的震动文件会让下次启动直接失败 (见 `load_vibration_tolerantly`)。
/// 同目录 rename 在 Windows 上走 MoveFileEx(REPLACE_EXISTING), 覆盖是原子的。
/// 临时名带 pid + 进程内序号: 同一目录下并行写多个配置文件 (测试/多实例) 互不踩踏。
pub(crate) fn write_atomic(path: &Path, contents: &str) -> std::io::Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let mut tmp = path.as_os_str().to_os_string();
    tmp.push(format!(
        ".{}.{}.tmp",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let tmp = std::path::PathBuf::from(tmp);
    fs::write(&tmp, contents)?;
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

/// ★v24.15: 把解析失败的文件挪到 `<名>.bad` (第二个坏文件加时间戳后缀), 返回落点。
fn quarantine_file(path: &Path) -> std::path::PathBuf {
    let mut bad = path.as_os_str().to_os_string();
    bad.push(".bad");
    let mut bad = std::path::PathBuf::from(bad);
    if bad.exists() {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let mut name = path.as_os_str().to_os_string();
        name.push(format!(".bad.{ts}"));
        bad = std::path::PathBuf::from(name);
    }
    if fs::rename(path, &bad).is_err() {
        let _ = fs::remove_file(path);
    }
    bad
}

impl AppConfig {
    /// Loads configuration from file, creating default if not found.
    ///
    /// # Errors
    ///
    /// Returns an error if file operations fail.
    pub fn load_or_create<P: AsRef<Path>>(path: P) -> anyhow::Result<Self> {
        let path = path.as_ref();
        if crate::pack::is_pack_path(path) {
            /* ★R2.23 单文件模式: 先把旧的散装 toml 打包迁移, 再按包读写 */
            let dir = path
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new("."));
            crate::pack::migrate_legacy_if_needed(dir)?;
            let mut config = if !path.exists() {
                let default_config = Self::default();
                default_config.save_to_file(path)?;
                default_config
            } else {
                Self::load_from_file(path)?
            };
            if !config.load_vibration_tolerantly(path) {
                config.vibration = VibrationConfig::default();
                config.vibration_presets = default_vibration_presets();
            }
            return Ok(config);
        }
        let mut config = if !path.exists() {
            let default_config = Self::default();
            default_config.save_to_file(path)?;
            default_config
        } else {
            Self::load_from_file(path)?
        };
        let vib_path = Self::vibration_path_for(path);
        config.migrate_legacy_vibration_file(&vib_path);
        /* ★v24.15: 容错载入 —— 损坏/半截的震动文件绝不能阻断启动 (v23.1 纪律:
         * 单条脏数据不得让程序起不来)。坏文件挪成 .bad 留档, 按出厂默认继续跑。 */
        if !config.load_vibration_tolerantly(&vib_path) {
            /* 该路线还没有自己的文件 = 首次使用: 一律出厂默认。
             * ★v24.15: 顺带堵住"老 Config.toml 里残留的 [vibration] 段"这条跨路线通道 ——
             * 两条路线共用一份参数的年代, 参数可能被写在 Config.toml 里, 现在只认路线文件。 */
            config.vibration = VibrationConfig::default();
            config.vibration_presets = default_vibration_presets();
        }
        Ok(config)
    }

    /// Returns the sibling Vibration.toml path (基路径) for a Config.toml path.
    /// 注意: 这是**基路径**, 实际读写在 `vibration_route_path_for` 按路线换算。
    pub fn vibration_path_for<P: AsRef<Path>>(path: P) -> std::path::PathBuf {
        let p = path.as_ref();
        /* ★R2.23 单文件模式: 包本身就是震动设定的"基路径", 不再有旁边文件 */
        if crate::pack::is_pack_path(p) {
            return p.to_path_buf();
        }
        let dir = p.parent().unwrap_or_else(|| std::path::Path::new("."));
        dir.join(VIBRATION_FILE)
    }

    /// ★v24.14: 基路径 → 当前路线的震动设定文件路径。
    ///
    /// S1 (ACT1 老方案) → `Vibration-ACT.toml`; S4+ (现行新方案) → 基路径 `Vibration.toml`。
    /// 两条路线各读写自己的文件, 实时参数与预设列表都不共享 —— 修的是"S1 的 ACT 特调
    /// 漏进 S4 手感 / S4 调参污染 ACT"这条互相干扰的老问题。
    pub fn vibration_route_path_for<P: AsRef<Path>>(path: P, legacy: bool) -> std::path::PathBuf {
        let p = path.as_ref();
        /* ★R2.23 单文件模式: 两条路线都在同一个包里, 由子表名区分, 路径不换算 */
        if crate::pack::is_pack_path(p) {
            return p.to_path_buf();
        }
        if legacy {
            p.with_file_name(VIBRATION_FILE_ACT)
        } else {
            p.to_path_buf()
        }
    }

    /// ★v24.14: 一次性迁移 —— v24.13 及以前两条路线共用 `Vibration.toml`。
    ///
    /// 当前路线为 S1 (ACT) 且 `Vibration-ACT.toml` 尚不存在时, 把现有 `Vibration.toml`
    /// **整体搬**过去 (此前 `[vibration]` 段一直是"当前路线"那一套)。原文件随之消失,
    /// 于是 S4 首次切换时按出厂默认重新初始化 —— ACT 特调不会漏进 S4。
    /// 返回是否已把数据放到 ACT 文件里。
    pub fn migrate_legacy_vibration_file<P: AsRef<Path>>(&self, base: P) -> bool {
        if !self.vib_legacy_client {
            return false; /* S4 路线: 基路径就是它自己的文件 */
        }
        let base = base.as_ref();
        let act = Self::vibration_route_path_for(base, true);
        if act.exists() || !base.exists() {
            return false;
        }
        /* 同目录 rename = 原子搬移; 失败保持原状, 下次启动再试 */
        if fs::rename(base, &act).is_ok() {
            return true;
        }
        /* rename 失败 (文件被占用 / 第二个实例在读): 退化为拷贝 —— 宁可原文件多留一份
         * (S4 侧最多是旧值), 也不能让 ACT 侧读不到数据而静默回到出厂默认。 */
        match fs::copy(base, &act) {
            Ok(_) => {
                eprintln!(
                    "vibration: 迁移 {} → {} 用 rename 失败, 已拷贝 (原文件保留)",
                    base.display(),
                    act.display()
                );
                true
            }
            Err(e) => {
                eprintln!(
                    "vibration: 迁移 {} → {} 失败 ({e}); 本次按 ACT 文件缺失处理",
                    base.display(),
                    act.display()
                );
                false
            }
        }
    }

    /// Loads configuration from a TOML file.
    ///
    /// # Errors
    ///
    /// Returns an error if the file cannot be read or parsed.
    pub fn load_from_file<P: AsRef<Path>>(path: P) -> anyhow::Result<Self> {
        let path = path.as_ref();
        if crate::pack::is_pack_path(path) {
            let doc = crate::pack::read_doc(path)?;
            let config: AppConfig = match doc
                .as_ref()
                .and_then(|d| crate::pack::section(d, crate::pack::SEC_CONFIG))
            {
                Some(sec) => crate::pack::from_value(sec)
                    .map_err(|e| anyhow::anyhow!("打包文件 [config] 段解析失败: {e}"))?,
                None => AppConfig::default(),
            };
            return Ok(Self::normalize_loaded(config));
        }
        let content = fs::read_to_string(path)?;
        let config: AppConfig = toml::from_str(&content)?;
        Ok(Self::normalize_loaded(config))
    }

    /// 加载后的统一归一化 (旧 Config.toml 与打包 [config] 段共用)。
    fn normalize_loaded(mut config: Self) -> Self {
        // Validate configuration
        if config.input_timeout < 2 {
            config.input_timeout = 2;
        }
        if config.interval < 5 {
            config.interval = 5;
        }
        if config.event_duration < 2 {
            config.event_duration = 2;
        }

        // Deduplicate process whitelist (忽略大小写去重 —— 匹配本身不分大小写,
        // 大小写不同的重复条目留着只会让列表看起来脏)
        config.process_whitelist.sort();
        config.process_whitelist.dedup_by(|a, b| a.eq_ignore_ascii_case(b));

        /* ★v24.15: `vibration_presets` 现在是 `#[serde(skip)]` (不从 Config.toml 读),
         * 反序列化后是空表 —— 补上内置预设, 再由路线文件覆盖。
         * 空表会让预设下拉整个空掉 ("还原默认" 之外无路可退)。 */
        if config.vibration_presets.is_empty() {
            config.vibration_presets = default_vibration_presets();
        }

        // 注意: load 路径不得有任何写副作用。旧版曾在此对 LS_Left/LS_Right
        // 强制开启双击并 save_to_file——彼时 vibration 还是 serde 默认值,
        // 会把磁盘上的 Vibration.toml 整体覆盖成默认 (用户自建预设/调参清空),
        // 且用户手动关闭的双击每次启动都被改回。双击现在完全由 GUI/配置文件决定。

        config
    }

    /// Saves configuration to a TOML file.
    ///
    /// # Errors
    ///
    /// Returns an error if the file cannot be written or serialized.
    pub fn save_to_file<P: AsRef<Path>>(&self, path: P) -> anyhow::Result<()> {
        let path = path.as_ref();
        if crate::pack::is_pack_path(path) {
            let config_val = self.config_save_value()?;
            let vib_val = self.vibration_section_value()?;
            let route = crate::pack::route_section(self.vib_legacy_client);
            crate::pack::set_sections(
                path,
                &[(crate::pack::SEC_CONFIG, config_val), (route, vib_val)],
            )?;
            return Ok(());
        }
        self.save_config_only(path)?;
        // Vibration settings go to the current route's own file
        // (S1 → Vibration-ACT.toml; S4+ → Vibration.toml), see save_vibration_to_file.
        let vib_path = Self::vibration_path_for(path);
        self.save_vibration_to_file(vib_path)?;
        Ok(())
    }

    /// ★v24.14: 只写 Config.toml, **不碰**震动设定文件。
    ///
    /// 供"紧接着还要切换震动路线"的场景用 (见 settings_dialog): 那一刻 `vib_legacy_client`
    /// 已是新路线, 而 `vibration` 仍属于旧路线 —— 走 `save_to_file` 会把旧路线的参数
    /// 写进新路线的文件, 覆盖掉新路线原有的那套。切换前后由 `switch_vibration_edition_to`
    /// 自己负责两份文件的读写。
    ///
    /// # Errors
    ///
    /// Returns an error if the file cannot be written or serialized.
    pub fn save_config_only<P: AsRef<Path>>(&self, path: P) -> anyhow::Result<()> {
        let path = path.as_ref();
        if crate::pack::is_pack_path(path) {
            let config_val = self.config_save_value()?;
            crate::pack::set_section(path, crate::pack::SEC_CONFIG, config_val)?;
            return Ok(());
        }
        // 纯 serde 序列化: 字段清单以 AppConfig 结构体为唯一事实来源,
        // 杜绝手工模板漏行 (此前 rawinput_capture_mode 与预设 double_tap_*
        // 曾静默丢失; 用户输入引号未转义、current_preset 归错节同源)。
        let header = "\
             # ═══════════════════════════════════════════════════════\n\
             #  🌸 Sorahk Configuration File 🌸\n\
             # ═══════════════════════════════════════════════════════\n\
             # 本文件由程序自动管理: 请在 GUI 内修改设置, 手改内容会在下次保存时被覆盖。\n\
             #\n\
             # 字段速查:\n\
             #   language = \"English\" / \"SimplifiedChinese\" / \"TraditionalChinese\" / \"Japanese\"\n\
             #   xinput_capture_mode / rawinput_capture_mode = \"DiagonalPriority\" / \"MostSustained\" / \"LastStable\"\n\
             #   组合键: 用 + 连接, 如 \"LALT+1\"; 左右修饰键区分: \"LALT1\" 只响应左 Alt\n\
             #   鼠标按键: LBUTTON / RBUTTON / MBUTTON / XBUTTON1 / XBUTTON2\n\
             #   鼠标移动/滚轮: MOUSE_UP / MOUSE_DOWN / MOUSE_LEFT / MOUSE_RIGHT / SCROLL_UP / SCROLL_DOWN\n\
             #   手柄: GAMEPAD_VID_按钮名, 组合用 + 连接, 如 \"GAMEPAD_045E_LT+A\"\n\
             #   Raw Input 设备: DEVICE_VID_PID_SERIAL_Bx.x (首次使用会在 GUI 引导激活)\n\
             #\n\
             # 震动设置在旁边的 Vibration.toml (S1 ACT 路线为 Vibration-ACT.toml, 两者互不干扰);\n\
             # 全职业微调在 JobVibration.toml。\n\
             \n\
             ";
        // 保存任何入口都捕获活跃投影，过期槽不能覆盖刚调过的参数。
        let mut snapshot = self.clone();
        snapshot.audio_haptics.capture_active_mode();
        let body = toml::to_string_pretty(&snapshot)?;
        write_atomic(path, &format!("{header}{body}"))?;
        Ok(())
    }
    /// Saves vibration settings + presets to the **current route's** vibration file.
    ///
    /// 入参是基路径 (见 `vibration_path_for`); 路线由 `self.vib_legacy_client` 决定 ——
    /// S1 → `Vibration-ACT.toml`, S4+ → `Vibration.toml`。两路线互不覆盖。
    ///
    /// # Errors
    ///
    /// Returns an error if the file cannot be written.
    pub fn save_vibration_to_file<P: AsRef<Path>>(&self, path: P) -> anyhow::Result<()> {
        let path = path.as_ref();
        if crate::pack::is_pack_path(path) {
            let legacy = self.vib_legacy_client;
            return self.save_vibration_pack_route(path, legacy);
        }
        let target = Self::vibration_route_path_for(path, self.vib_legacy_client);
        self.save_vibration_exact_file(target)
    }

    /// 写入**指定**文件 (不做路线换算; 仅供路线切换与测试显式指定路线文件)。
    ///
    /// # Errors
    ///
    /// Returns an error if the file cannot be written.
    pub fn save_vibration_exact_file<P: AsRef<Path>>(&self, path: P) -> anyhow::Result<()> {
        if crate::pack::is_pack_path(path.as_ref()) {
            let legacy = self.vib_legacy_client;
            return self.save_vibration_pack_route(path.as_ref(), legacy);
        }
        #[derive(Serialize)]
        struct VibrationFile<'a> {
            vibration: &'a VibrationConfig,
            vibration_presets: &'a [VibrationPreset],
        }
        // 纯 serde 序列化 (同 save_to_file: 字段清单以结构体为唯一事实来源)。
        let header = "\
             # ═══════════════════════════════════════════════════════\n\
             #  🌸 Sorahk Vibration Settings (独立文件) 🌸\n\
             # ═══════════════════════════════════════════════════════\n\
             # 独立于 Config.toml, 由程序自动管理 (GUI 内修改, 手改会在下次保存时被覆盖)。\n\
             # 本文件对应当前客户端路线: S1 ACT → Vibration-ACT.toml; S4+ 新版 → Vibration.toml。\n\
             # 两条路线各读写自己的文件, 互不干扰。\n\
             # 需要 us_extend_dll\\DfoVibration.dll 注入游戏才有震动事件来源。\n\
             # advanced_enabled 仅控制 UI 是否展开精细调校; 高级参数始终使用本文件保存的值。\n\
             \n\
             ";
        let doc = VibrationFile {
            vibration: &self.vibration,
            vibration_presets: &self.vibration_presets,
        };
        write_atomic(path.as_ref(), &format!("{header}{}", toml::to_string_pretty(&doc)?))?;
        Ok(())
    }

    /// Loads vibration settings from the **current route's** vibration file.
    /// Returns Ok(false) if the file does not exist (caller keeps defaults).
    ///
    /// # Errors
    ///
    /// Returns an error if the file exists but cannot be parsed.
    pub fn load_vibration_from_file<P: AsRef<Path>>(&mut self, path: P) -> anyhow::Result<bool> {
        let path = path.as_ref();
        if crate::pack::is_pack_path(path) {
            let legacy = self.vib_legacy_client;
            return self.load_vibration_pack_route(path, legacy, false);
        }
        let target = Self::vibration_route_path_for(path, self.vib_legacy_client);
        self.load_vibration_exact_file(target, false)
    }

    /// ★v24.15: 启动用容错载入 —— 解析失败**不报错**, 把坏文件挪成 `.bad` 留档后按默认继续。
    ///
    /// 修的是"震动文件坏掉 → 程序完全起不来"(与 v23.1 修坏触发键同一类纪律:
    /// 单条脏数据绝不阻断启动)。返回该路线文件是否存在且已载入。
    pub fn load_vibration_tolerantly<P: AsRef<Path>>(&mut self, base: P) -> bool {
        let base = base.as_ref();
        if crate::pack::is_pack_path(base) {
            let legacy = self.vib_legacy_client;
            return match self.load_vibration_pack_route(base, legacy, false) {
                Ok(exists) => exists,
                Err(e) => {
                    eprintln!(
                        "vibration(pack): {} read error ({e}); using defaults",
                        base.display()
                    );
                    false
                }
            };
        }
        let target = Self::vibration_route_path_for(base, self.vib_legacy_client);
        match self.load_vibration_exact_file(&target, false) {
            Ok(exists) => exists,
            Err(e) => {
                let bad = quarantine_file(&target);
                eprintln!(
                    "vibration: {} 解析失败 ({e}); 已改名为 {} , 本次按出厂默认继续 (用户配置未丢, 可手工修回)",
                    target.display(),
                    bad.display()
                );
                false
            }
        }
    }

    /// 从**指定**文件载入 (不做路线换算)。返回文件是否存在并已解析。
    ///
    /// `force = false` (启动): 走"pristine 才不覆盖"保护 —— 全零/空预设的残缺文件
    /// 不会把内存里的默认值冲掉。`force = true` (路线切换): 存在即整份覆盖,
    /// 否则切到空文件时会留着上一条路线的参数。
    ///
    /// # Errors
    ///
    /// Returns an error if the file exists but cannot be parsed.
    pub fn load_vibration_exact_file<P: AsRef<Path>>(
        &mut self,
        path: P,
        force: bool,
    ) -> anyhow::Result<bool> {
        let path = path.as_ref();
        if crate::pack::is_pack_path(path) {
            let legacy = self.vib_legacy_client;
            return self.load_vibration_pack_route(path, legacy, force);
        }
        if !path.exists() {
            return Ok(false);
        }
        let content = fs::read_to_string(path)?;
        #[derive(Deserialize)]
        struct VibFile {
            #[serde(default)]
            vibration: VibrationConfig,
            #[serde(default)]
            vibration_presets: Vec<VibrationPreset>,
        }
        let file: VibFile = toml::from_str(&content)?;
        let pristine = file.vibration.attack_gain == 0
            && file.vibration.master_gain == 0
            && !file.vibration.advanced_enabled
            && file.vibration_presets.is_empty();
        if force {
            /* 整份覆盖: 参数照收, 预设为空则回到内置表 (不把另一条路线的预设带过来) */
            self.vibration = file.vibration;
            self.vibration_presets = if file.vibration_presets.is_empty() {
                default_vibration_presets()
            } else {
                file.vibration_presets
            };
        } else {
            if !pristine {
                self.vibration = file.vibration;
            }
            if !file.vibration_presets.is_empty() {
                self.vibration_presets = file.vibration_presets;
            }
        }
        Ok(true)
    }

    /// ★R2.23: 保存用配置快照 (捕获活跃音频投影) 序列化为 TOML 值。
    fn config_save_value(&self) -> anyhow::Result<toml::Value> {
        let mut snapshot = self.clone();
        snapshot.audio_haptics.capture_active_mode();
        crate::pack::to_value(&snapshot)
    }

    /// ★R2.23: 当前路线震动设定 (参数 + 预设) 序列化为 TOML 值。
    fn vibration_section_value(&self) -> anyhow::Result<toml::Value> {
        #[derive(Serialize)]
        struct VibrationSection<'a> {
            vibration: &'a VibrationConfig,
            vibration_presets: &'a [VibrationPreset],
        }
        crate::pack::to_value(&VibrationSection {
            vibration: &self.vibration,
            vibration_presets: &self.vibration_presets,
        })
    }

    /// ★R2.23: 把当前震动设定写进包里的指定路线子表。
    fn save_vibration_pack_route(&self, path: &Path, legacy: bool) -> anyhow::Result<()> {
        let val = self.vibration_section_value()?;
        crate::pack::set_section(path, crate::pack::route_section(legacy), val)
    }

    /// ★R2.23: 从包里的指定路线子表读震动设定 (返回该段是否存在)。
    fn load_vibration_pack_route(
        &mut self,
        path: &Path,
        legacy: bool,
        force: bool,
    ) -> anyhow::Result<bool> {
        let doc = match crate::pack::read_doc(path)? {
            Some(doc) => doc,
            None => return Ok(false),
        };
        let sec = match crate::pack::section(&doc, crate::pack::route_section(legacy)) {
            Some(sec) => sec,
            None => return Ok(false),
        };
        self.apply_vibration_section(sec, force)?;
        Ok(true)
    }

    /// ★R2.23: 把包里 [vibration_*] 子表应用到内存 (与旧文件载入同语义)。
    fn apply_vibration_section(&mut self, sec: &toml::Value, force: bool) -> anyhow::Result<()> {
        #[derive(Deserialize)]
        struct VibFile {
            #[serde(default)]
            vibration: VibrationConfig,
            #[serde(default)]
            vibration_presets: Vec<VibrationPreset>,
        }
        let file: VibFile = crate::pack::from_value(sec)?;
        let pristine = file.vibration.attack_gain == 0
            && file.vibration.master_gain == 0
            && !file.vibration.advanced_enabled
            && file.vibration_presets.is_empty();
        if force {
            self.vibration = file.vibration;
            self.vibration_presets = if file.vibration_presets.is_empty() {
                default_vibration_presets()
            } else {
                file.vibration_presets
            };
        } else {
            if !pristine {
                self.vibration = file.vibration;
            }
            if !file.vibration_presets.is_empty() {
                self.vibration_presets = file.vibration_presets;
            }
        }
        Ok(())
    }

    /// ★v24.14: 切换客户端路线 (S1/S4) —— 两条路线各自读写独立文件, 互不干预。
    ///
    /// 步骤: ① 当前这套参数先落进**它所属**路线的文件;
    /// ② 换路线标记 (之后所有保存自动走新路线的文件);
    /// ③ 载入目标路线的文件。
    ///
    /// 返回值: `true` = 目标路线有历史文件 (已整份载入);
    /// `false` = 目标路线首次使用 (已置为该路线出厂默认, **调用方应套该路线内置默认预设**)。
    /// 文件读写失败不阻断切换 —— 一律按"首次使用"处理 (返回 `false`, 交由调用方套默认)。
    pub fn switch_vibration_edition_to<P: AsRef<Path>>(
        &mut self,
        base: P,
        from_legacy: bool,
        to_legacy: bool,
    ) -> bool {
        if from_legacy == to_legacy {
            return true;
        }
        let base = base.as_ref();
        if crate::pack::is_pack_path(base) {
            let _ = self.save_vibration_pack_route(base, from_legacy);
            self.vib_legacy_client = to_legacy;
            return match self.load_vibration_pack_route(base, to_legacy, true) {
                Ok(true) => true,
                _ => {
                    self.vibration = VibrationConfig::default();
                    self.vibration_presets = default_vibration_presets();
                    false
                }
            };
        }
        /* ① 当前这套先落盘到旧路线的文件 */
        let _ = self.save_vibration_exact_file(Self::vibration_route_path_for(base, from_legacy));
        /* ② 换路线标记 */
        self.vib_legacy_client = to_legacy;
        /* ③ 载入目标路线文件 */
        let target = Self::vibration_route_path_for(base, to_legacy);
        match self.load_vibration_exact_file(&target, true) {
            Ok(true) => true,
            _ => {
                /* 首次使用该路线: 置出厂默认 (预设列表也回到内置表, 免带上一条路线的自建项) */
                self.vibration = VibrationConfig::default();
                self.vibration_presets = default_vibration_presets();
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn get_test_config_path(name: &str) -> PathBuf {
        use std::time::{SystemTime, UNIX_EPOCH};
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let mut path = std::env::temp_dir();
        path.push(format!("sorahk_test_{}_{}.toml", name, timestamp));
        path
    }

    fn cleanup_test_file(path: &PathBuf) {
        let _ = fs::remove_file(path);
    }

    /// ★v24.14: 两路线各写各的文件 —— S1 只碰 Vibration-ACT.toml, S4 只碰 Vibration.toml。
    #[test]
    fn vibration_route_paths_are_separate_files() {
        let s4 = AppConfig::vibration_route_path_for("Vibration.toml", false);
        let s1 = AppConfig::vibration_route_path_for("Vibration.toml", true);
        assert_eq!(s4, PathBuf::from("Vibration.toml"));
        assert_eq!(s1, PathBuf::from("Vibration-ACT.toml"));
        /* 带目录的基路径同样只换文件名 */
        assert_eq!(
            AppConfig::vibration_route_path_for(r"D:\game\Vibration.toml", true),
            PathBuf::from(r"D:\game\Vibration-ACT.toml")
        );
    }

    /// ★v24.14: S1/S4 参数与预设各存一份文件, 切换路线来回不串味。
    #[test]
    fn vibration_edition_switch_uses_independent_files() {
        let dir = std::env::temp_dir().join(format!(
            "sorahk_vib_route_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let base = dir.join("Vibration.toml");
        let mut c = AppConfig::default();
        /* S4 侧特征值 (含自建预设名, 验证预设列表也随文件隔离) */
        c.vibration.rank_duration = 2222;
        c.vibration.advanced[7] = 777;
        c.vibration_presets.push(VibrationPreset {
            name: "S4自建".to_string(),
            ..c.vibration_presets[0].clone()
        });

        /* 切到 S1: 首次使用 → false (调用方套该路线内置默认预设), 参数重置 */
        assert!(!c.switch_vibration_edition_to(&base, false, true));
        assert!(c.vib_legacy_client);
        assert_eq!(
            c.vibration.rank_duration,
            VibrationConfig::default().rank_duration,
            "S1 首次使用不应沿用 S4 参数"
        );
        assert!(
            !c.vibration_presets.iter().any(|p| p.name == "S4自建"),
            "首次使用 S1 应回到内置预设表, 不带 S4 自建项"
        );
        /* S1 侧特征值 */
        c.vibration.rank_duration = 3333;
        c.vibration.advanced[7] = 888;
        /* 切回 S4: 从头文件里还原 S4 那套 (含自建预设) */
        assert!(c.switch_vibration_edition_to(&base, true, false), "S4 有历史文件");
        assert!(!c.vib_legacy_client);
        assert_eq!(c.vibration.rank_duration, 2222);
        assert_eq!(c.vibration.advanced[7], 777);
        assert!(c.vibration_presets.iter().any(|p| p.name == "S4自建"));
        /* 再切回 S1: 还原 S1 那套 (且不含 S4 自建项) */
        assert!(c.switch_vibration_edition_to(&base, false, true), "S1 有历史文件");
        assert_eq!(c.vibration.rank_duration, 3333);
        assert_eq!(c.vibration.advanced[7], 888);
        assert!(!c.vibration_presets.iter().any(|p| p.name == "S4自建"));
        /* 两个文件都真实存在 */
        assert!(base.exists(), "S4 文件");
        assert!(dir.join("Vibration-ACT.toml").exists(), "S1 文件");
        /* 同路线切换是 no-op */
        assert!(c.switch_vibration_edition_to(&base, true, true));
        let _ = fs::remove_dir_all(&dir);
    }

    /// ★v24.14: 路线专属文件按 vib_legacy_client 自动选路 (save/load 的入参只是基路径)。
    #[test]
    fn vibration_save_load_follows_route() {
        let dir = std::env::temp_dir().join(format!(
            "sorahk_vib_follow_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let base = dir.join("Vibration.toml");
        let mut s1 = AppConfig::default();
        s1.vib_legacy_client = true;
        s1.vibration.rank_duration = 4444;
        s1.save_vibration_to_file(&base).unwrap();
        assert!(
            dir.join("Vibration-ACT.toml").exists() && !base.exists(),
            "S1 路线只能写 Vibration-ACT.toml"
        );
        let mut s4 = AppConfig::default();
        s4.vibration.rank_duration = 5555;
        s4.save_vibration_to_file(&base).unwrap();
        assert!(base.exists(), "S4 路线写 Vibration.toml");
        /* ACT 文件不被 S4 的保存覆盖 */
        let mut probe = AppConfig::default();
        assert!(probe
            .load_vibration_exact_file(dir.join("Vibration-ACT.toml"), true)
            .unwrap());
        assert_eq!(probe.vibration.rank_duration, 4444);
        let _ = fs::remove_dir_all(&dir);
    }

    /// ★v24.14: 老用户升级迁移 —— S1 路线 + 只有 Vibration.toml → 整体搬成 Vibration-ACT.toml,
    /// 原文件消失 (S4 首次切换时按出厂默认重建, ACT 参数不留进 S4)。
    #[test]
    fn legacy_shared_vibration_file_migrates_to_act_file() {
        let dir = std::env::temp_dir().join(format!(
            "sorahk_vib_migrate_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let base = dir.join("Vibration.toml");
        /* 造一份"老共享文件": 先按 S4 写, 再手工搬到基路径 (模拟升级前状态) */
        let mut old = AppConfig::default();
        old.vibration.rank_duration = 6666;
        old.save_vibration_to_file(&base).unwrap();
        assert!(base.exists());

        /* 升级后: 用户在 S1 路线 → 迁移 */
        let mut c = AppConfig::default();
        c.vib_legacy_client = true;
        assert!(c.migrate_legacy_vibration_file(&base));
        assert!(!base.exists(), "迁移后原共享文件应消失");
        assert!(dir.join("Vibration-ACT.toml").exists());
        /* 迁移过来的参数能被 S1 路线读到 */
        assert!(c.load_vibration_from_file(&base).unwrap());
        assert_eq!(c.vibration.rank_duration, 6666);
        /* 再来一次是 no-op (ACT 文件已在 / 基路径已不存在) */
        assert!(!c.migrate_legacy_vibration_file(&base));
        /* S4 路线不迁移 */
        let mut s4 = AppConfig::default();
        assert!(!s4.migrate_legacy_vibration_file(&base));
        let _ = fs::remove_dir_all(&dir);
    }

    /// ★v24.14: 迁移不覆盖已有的 ACT 文件 (用户已切换过的情形)。
    #[test]
    fn migration_keeps_existing_act_file() {
        let dir = std::env::temp_dir().join(format!(
            "sorahk_vib_migrate_keep_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let base = dir.join("Vibration.toml");
        let mut c = AppConfig::default();
        c.vibration.rank_duration = 1000;
        c.save_vibration_to_file(&base).unwrap();
        c.vib_legacy_client = true;
        c.vibration.rank_duration = 2000;
        c.save_vibration_to_file(&base).unwrap(); /* 写进 Vibration-ACT.toml */
        /* Vibration.toml 重现 (S4 侧写过) 时也不得搬移覆盖 */
        let mut s4 = AppConfig::default();
        s4.vibration.rank_duration = 3000;
        s4.save_vibration_to_file(&base).unwrap();
        assert!(!c.migrate_legacy_vibration_file(&base));
        let mut probe = AppConfig::default();
        assert!(probe
            .load_vibration_exact_file(dir.join("Vibration-ACT.toml"), true)
            .unwrap());
        assert_eq!(probe.vibration.rank_duration, 2000, "ACT 文件保持原值");
        let _ = fs::remove_dir_all(&dir);
    }

    /// ★v24.14: 设置页"先落盘再切路线"的顺序保护 —— `save_config_only` 不得碰震动文件。
    /// 那一刻 `vib_legacy_client` 已是新路线而 `vibration` 仍属旧路线, 若走 `save_to_file`
    /// 就会把旧路线参数写进新路线的文件, 把新路线原有的那套覆盖掉。
    #[test]
    fn save_config_only_does_not_touch_vibration_files() {
        let dir = std::env::temp_dir().join(format!(
            "sorahk_cfg_only_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let base = dir.join("Vibration.toml");
        let cfg = dir.join("Config.toml");
        /* 两条路线各有一份历史 */
        let mut s4 = AppConfig::default();
        s4.vibration.rank_duration = 1111;
        s4.save_vibration_to_file(&base).unwrap();
        let mut s1 = AppConfig::default();
        s1.vib_legacy_client = true;
        s1.vibration.rank_duration = 2222;
        s1.save_vibration_to_file(&base).unwrap();

        /* 模拟设置页那一刻的错配状态: 标记已是 S1, 参数还是 S4 那套 */
        let mut dlg = AppConfig::default();
        dlg.vib_legacy_client = true;
        dlg.vibration.rank_duration = 1111;
        dlg.save_config_only(&cfg).unwrap();
        assert!(cfg.exists(), "Config.toml 照常写");

        /* 两份震动文件都不许被动过 */
        let mut probe = AppConfig::default();
        assert!(probe
            .load_vibration_exact_file(dir.join("Vibration-ACT.toml"), true)
            .unwrap());
        assert_eq!(probe.vibration.rank_duration, 2222, "ACT 文件未被错配状态覆盖");
        let mut probe2 = AppConfig::default();
        assert!(probe2.load_vibration_exact_file(&base, true).unwrap());
        assert_eq!(probe2.vibration.rank_duration, 1111, "S4 文件保持原值");

        /* 紧随其后的真正切换: from=S4 (参数属于 S4) → 载入 ACT 那套 */
        let mut c = AppConfig::default();
        c.vibration.rank_duration = 1111;
        assert!(c.switch_vibration_edition_to(&base, false, true));
        assert_eq!(c.vibration.rank_duration, 2222, "切到 S1 应载入 ACT 文件那套");
        let _ = fs::remove_dir_all(&dir);
    }

    /// ★v24.14: `force` 载入是"整份覆盖" —— 目标文件没有预设时回内置表,
    /// 不把上一条路线的预设带进这条路线 (非 force 的启动保护仍保留内存里的旧预设)。
    #[test]
    fn force_load_does_not_keep_other_route_presets() {
        let dir = std::env::temp_dir().join(format!(
            "sorahk_force_load_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        let p = dir.join("Vibration-ACT.toml");
        fs::write(&p, "[vibration]\nattack_gain = 55\n").unwrap(); /* 只有参数, 无预设 */

        let mut c = AppConfig::default();
        c.vibration_presets.push(VibrationPreset {
            name: "上一条路线的自建".to_string(),
            ..c.vibration_presets[0].clone()
        });
        assert!(c.load_vibration_exact_file(&p, true).unwrap());
        assert_eq!(c.vibration.attack_gain, 55, "参数整份覆盖");
        assert!(
            !c.vibration_presets.iter().any(|x| x.name == "上一条路线的自建"),
            "force 载入不得残留旧路线预设"
        );
        assert!(c.vibration_presets.iter().any(|x| x.name == "默认"), "回内置预设表");

        let mut d = AppConfig::default();
        d.vibration_presets.push(VibrationPreset {
            name: "启动前内存里就有的".to_string(),
            ..d.vibration_presets[0].clone()
        });
        assert!(d.load_vibration_exact_file(&p, false).unwrap());
        assert!(
            d.vibration_presets.iter().any(|x| x.name == "启动前内存里就有的"),
            "非 force: 文件无预设时保留内存里的预设"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// ★v24.18: 首次运行默认进**完整界面** (既不是经典也不是极简), 且震动默认开。
    #[test]
    fn first_run_defaults_to_full_ui_with_vibration_on() {
        let c = AppConfig::default();
        assert!(!c.classic_mode, "经典模式默认必须关 (首次运行要进完整界面)");
        assert!(!c.minimal_mode, "极简模式默认必须关");
        assert!(
            VibrationConfig::default().enabled,
            "震动默认开 (DFO 玩家状态下默认开; 「仅用连发」由向导/设置改成关)"
        );
    }

    #[test]
    fn test_default_config_creation() {
        let config = AppConfig::default();

        assert!(config.show_tray_icon);
        assert!(config.show_notifications);
        assert!(!config.always_on_top);
        assert!(!config.dark_mode);
        assert_eq!(config.switch_key, "", "★R2.17: 默认不占用任何切换键");
        assert_eq!(config.input_timeout, 5);
        assert_eq!(config.interval, 5);
        assert_eq!(config.event_duration, 5);
        assert_eq!(config.worker_count, 0);
        assert!(config.process_whitelist.is_empty());
        /* ★R2.19d: 出厂默认干净 —— 无映射、无预设、无当前预设 */
        assert!(config.mappings.is_empty());
        assert!(config.presets.is_empty());
        assert_eq!(config.current_preset, "");
    }

    #[test]
    fn test_config_save_and_load() {
        let path = get_test_config_path("save_and_load");
        cleanup_test_file(&path); // Clean up before test

        let mut config = AppConfig::default();
        config.show_tray_icon = false;
        config.show_notifications = false;
        config.always_on_top = true;
        config.dark_mode = true;
        config.switch_key = "F12".to_string();
        config.input_timeout = 20;
        config.interval = 10;
        config.event_duration = 15;
        config.worker_count = 4;

        config.save_to_file(&path).expect("Failed to save config");

        let loaded_config = AppConfig::load_from_file(&path).expect("Failed to load config");

        assert_eq!(loaded_config.show_tray_icon, config.show_tray_icon);
        assert_eq!(loaded_config.show_notifications, config.show_notifications);
        assert_eq!(loaded_config.always_on_top, config.always_on_top);
        assert_eq!(loaded_config.dark_mode, config.dark_mode);
        assert_eq!(loaded_config.switch_key, config.switch_key);
        assert_eq!(loaded_config.input_timeout, config.input_timeout);
        assert_eq!(loaded_config.interval, config.interval);
        assert_eq!(loaded_config.event_duration, config.event_duration);
        assert_eq!(loaded_config.worker_count, config.worker_count);

        cleanup_test_file(&path);
    }

    #[test]
    fn test_config_validation_input_timeout() {
        let path = get_test_config_path("validation_timeout");
        cleanup_test_file(&path);

        let content = r#"
            show_tray_icon = true
            show_notifications = true
            switch_key = "DELETE"
            input_timeout = 1
            interval = 5
            event_duration = 5
            worker_count = 0
            process_whitelist = []
            mappings = []
        "#;

        fs::write(&path, content).expect("Failed to write test config");

        let config = AppConfig::load_from_file(&path).expect("Failed to load config");
        assert!(
            config.input_timeout >= 2,
            "Input timeout should be clamped to minimum 2"
        );

        cleanup_test_file(&path);
    }

    #[test]
    fn test_config_validation_interval() {
        let path = get_test_config_path("validation_interval");
        cleanup_test_file(&path);

        let content = r#"
            show_tray_icon = true
            show_notifications = true
            switch_key = "DELETE"
            input_timeout = 10
            interval = 2
            event_duration = 5
            worker_count = 0
            process_whitelist = []
            mappings = []
        "#;

        fs::write(&path, content).expect("Failed to write test config");

        let config = AppConfig::load_from_file(&path).expect("Failed to load config");
        assert!(
            config.interval >= 5,
            "Interval should be clamped to minimum 5"
        );

        cleanup_test_file(&path);
    }

    #[test]
    fn test_config_validation_event_duration() {
        let path = get_test_config_path("validation_duration");
        cleanup_test_file(&path);

        let content = r#"
            show_tray_icon = true
            show_notifications = true
            switch_key = "DELETE"
            input_timeout = 10
            interval = 5
            event_duration = 2
            worker_count = 0
            process_whitelist = []
            mappings = []
        "#;

        fs::write(&path, content).expect("Failed to write test config");

        let config = AppConfig::load_from_file(&path).expect("Failed to load config");
        assert!(
            config.event_duration >= 2,
            "Event duration should be clamped to minimum 2"
        );

        cleanup_test_file(&path);
    }

    #[test]
    fn test_load_or_create_missing_file() {
        let path = get_test_config_path("missing_file");
        cleanup_test_file(&path);

        let config = AppConfig::load_or_create(&path).expect("Failed to load or create config");

        assert!(path.exists(), "Config file should be created");
        assert_eq!(config.switch_key, "", "★R2.17: 默认不占用任何切换键");
        assert_eq!(config.interval, 5);

        cleanup_test_file(&path);
    }

    #[test]
    fn test_load_or_create_existing_file() {
        let path = get_test_config_path("existing_file");
        cleanup_test_file(&path);

        let mut config = AppConfig::default();
        config.switch_key = "F11".to_string();
        config.save_to_file(&path).expect("Failed to save config");

        let loaded_config = AppConfig::load_or_create(&path).expect("Failed to load config");

        assert_eq!(loaded_config.switch_key, "F11");

        cleanup_test_file(&path);
    }

    #[test]
    fn test_key_mapping_with_overrides() {
        let mapping = 
            KeyMapping {
                sequence_text: String::new(),
            release_targets: Default::default(),
            trigger_key: "A".to_string(),
            target_keys: SmallVec::from_vec(vec!["B".to_string()]),
            interval: Some(10),
            event_duration: Some(8),
            turbo_enabled: true,
            move_speed: 5,
            double_tap_enabled: false,
            double_tap_gap_ms: default_double_tap_gap_ms(),
            run_enabled: false,
            run_threshold: 80,
            run_recheck: true,
            lock_enabled: false,

            note: String::new(),
        };

        assert_eq!(mapping.trigger_key, "A");
        assert_eq!(mapping.target_keys.as_slice(), &["B".to_string()]);
        assert_eq!(mapping.interval, Some(10));
        assert_eq!(mapping.event_duration, Some(8));
    }

    #[test]
    fn test_key_mapping_without_overrides() {
        let mapping = 
            KeyMapping {
                sequence_text: String::new(),
            release_targets: Default::default(),
            trigger_key: "C".to_string(),
            target_keys: SmallVec::from_vec(vec!["D".to_string()]),
            interval: None,
            event_duration: None,
            turbo_enabled: true,
            move_speed: 10,            double_tap_enabled: false,
            double_tap_gap_ms: default_double_tap_gap_ms(),
            run_enabled: false,
            run_threshold: 80,
            run_recheck: true,
            lock_enabled: false,

            note: String::new(),
        };

        assert_eq!(mapping.trigger_key, "C");
        assert_eq!(mapping.target_keys.as_slice(), &["D".to_string()]);
        assert_eq!(mapping.interval, None);
        assert_eq!(mapping.event_duration, None);
    }

    #[test]
    fn test_process_whitelist_serialization() {
        let path = get_test_config_path("whitelist");
        cleanup_test_file(&path);

        let mut config = AppConfig::default();
        config.process_whitelist = vec!["notepad.exe".to_string(), "chrome.exe".to_string()];

        config.save_to_file(&path).expect("Failed to save config");

        let loaded_config = AppConfig::load_from_file(&path).expect("Failed to load config");

        assert_eq!(loaded_config.process_whitelist.len(), 2);
        assert!(
            loaded_config
                .process_whitelist
                .contains(&"notepad.exe".to_string())
        );
        assert!(
            loaded_config
                .process_whitelist
                .contains(&"chrome.exe".to_string())
        );

        cleanup_test_file(&path);
    }

    /// ★白名单结构优化: 同名不同版本 exe 的两条完整路径条目必须原样序列化往返
    /// (TOML 基本多行字符串里反斜杠不能被转义吞掉)。
    #[test]
    fn test_process_whitelist_path_entries_serialization() {
        let path = get_test_config_path("whitelist_paths");
        cleanup_test_file(&path);

        let entries = vec![
            r"E:\games\A\DFO.exe".to_string(),
            r"E:\games\B\DFO.exe".to_string(),
        ];
        let mut config = AppConfig::default();
        config.process_whitelist = entries.clone();

        config.save_to_file(&path).expect("Failed to save config");
        let loaded = AppConfig::load_from_file(&path).expect("Failed to load config");

        assert_eq!(loaded.process_whitelist, entries);

        cleanup_test_file(&path);
    }

    #[test]
    fn test_language_serialization() {
        let languages = vec![
            Language::English,
            Language::SimplifiedChinese,
            Language::TraditionalChinese,
            Language::Japanese,
        ];

        for (idx, lang) in languages.iter().enumerate() {
            let path = get_test_config_path(&format!("language_{}", idx));
            cleanup_test_file(&path);

            let mut config = AppConfig::default();
            config.language = *lang;

            config.save_to_file(&path).expect("Failed to save config");
            let loaded_config = AppConfig::load_from_file(&path).expect("Failed to load config");

            assert_eq!(loaded_config.language, *lang);

            cleanup_test_file(&path);
        }
    }

    #[test]
    fn test_multiple_mappings_serialization() {
        let path = get_test_config_path("multiple_mappings");
        cleanup_test_file(&path);

        let mut config = AppConfig::default();
        config.mappings = vec![
            
                KeyMapping {
                    sequence_text: String::new(),
                release_targets: Default::default(),
                trigger_key: "A".to_string(),
                target_keys: SmallVec::from_vec(vec!["1".to_string()]),
                interval: Some(10),
                event_duration: Some(5),
                turbo_enabled: true,
                move_speed: 10,                double_tap_enabled: false,
                double_tap_gap_ms: default_double_tap_gap_ms(),
                run_enabled: false,
                run_threshold: 80,
                run_recheck: true,
                lock_enabled: false,

                note: String::new(),
            },
            
                KeyMapping {
                    sequence_text: String::new(),
                release_targets: Default::default(),
                trigger_key: "B".to_string(),
                target_keys: SmallVec::from_vec(vec!["2".to_string()]),
                interval: None,
                event_duration: None,
                turbo_enabled: true,
                move_speed: 10,                double_tap_enabled: false,
                double_tap_gap_ms: default_double_tap_gap_ms(),
                run_enabled: false,
                run_threshold: 80,
                run_recheck: true,
                lock_enabled: false,

                note: String::new(),
            },
            
                KeyMapping {
                    sequence_text: String::new(),
                release_targets: Default::default(),
                trigger_key: "F1".to_string(),
                target_keys: SmallVec::from_vec(vec!["SPACE".to_string()]),
                interval: Some(20),
                event_duration: Some(10),
                turbo_enabled: true,
                move_speed: 10,                double_tap_enabled: false,
                double_tap_gap_ms: default_double_tap_gap_ms(),
                run_enabled: false,
                run_threshold: 80,
                run_recheck: true,
                lock_enabled: false,

                note: String::new(),
            },
        ];

        config.save_to_file(&path).expect("Failed to save config");
        let loaded_config = AppConfig::load_from_file(&path).expect("Failed to load config");

        assert_eq!(loaded_config.mappings.len(), 3);
        assert_eq!(loaded_config.mappings[0].trigger_key, "A");
        assert_eq!(
            loaded_config.mappings[1].target_keys.as_slice(),
            &["2".to_string()]
        );
        assert_eq!(loaded_config.mappings[2].interval, Some(20));

        cleanup_test_file(&path);
    }

    #[test]
    fn test_config_load_invalid_toml() {
        let path = get_test_config_path("invalid_toml");
        cleanup_test_file(&path);

        // Write invalid TOML
        std::fs::write(&path, "invalid [[ toml \n syntax").expect("Failed to write");

        let result = AppConfig::load_from_file(&path);
        assert!(result.is_err());

        cleanup_test_file(&path);
    }

    #[test]
    fn test_config_load_nonexistent_file() {
        let path = get_test_config_path("nonexistent");

        // Ensure file doesn't exist
        let _ = std::fs::remove_file(&path);

        let result = AppConfig::load_from_file(&path);
        assert!(result.is_err());
    }

    #[test]
    fn test_config_with_extreme_values() {
        let path = get_test_config_path("extreme_values");
        cleanup_test_file(&path);

        let mut config = AppConfig::default();
        config.interval = 1000; // Very large interval
        config.event_duration = 500;
        config.input_timeout = 10000;
        config.worker_count = 64; // Large worker count

        config.save_to_file(&path).expect("Failed to save");
        let loaded = AppConfig::load_from_file(&path).expect("Failed to load");

        assert_eq!(loaded.interval, 1000);
        assert_eq!(loaded.event_duration, 500);
        assert_eq!(loaded.input_timeout, 10000);
        assert_eq!(loaded.worker_count, 64);

        cleanup_test_file(&path);
    }

    #[test]
    fn test_config_with_special_characters_in_process_name() {
        let path = get_test_config_path("special_chars");
        cleanup_test_file(&path);

        let mut config = AppConfig::default();
        config.process_whitelist = vec![
            "app-name.exe".to_string(),
            "app_name.exe".to_string(),
            "app123.exe".to_string(),
        ];

        config.save_to_file(&path).expect("Failed to save");
        let loaded = AppConfig::load_from_file(&path).expect("Failed to load");

        assert_eq!(loaded.process_whitelist.len(), 3);
        assert!(
            loaded
                .process_whitelist
                .contains(&"app-name.exe".to_string())
        );

        cleanup_test_file(&path);
    }

    #[test]
    fn test_config_save_to_readonly_path() {
        // This test verifies error handling for readonly paths
        // On Windows, we can't easily create readonly directories in tests
        // so we test with an invalid path
        let path = PathBuf::from("/nonexistent/invalid/path/config.toml");

        let config = AppConfig::default();
        let result = config.save_to_file(&path);

        assert!(result.is_err());
    }

    #[test]
    fn test_config_language_default() {
        let config = AppConfig::default();
        assert_eq!(config.language, Language::default());
    }

    #[test]
    fn test_config_with_duplicate_process_names() {
        let path = get_test_config_path("duplicate_processes");
        cleanup_test_file(&path);

        let mut config = AppConfig::default();
        config.process_whitelist = vec![
            "app.exe".to_string(),
            "app.exe".to_string(), // Duplicate
            "other.exe".to_string(),
        ];

        config.save_to_file(&path).expect("Failed to save");
        let loaded = AppConfig::load_from_file(&path).expect("Failed to load");

        assert_eq!(loaded.process_whitelist.len(), 2);

        cleanup_test_file(&path);
    }

    #[test]
    fn test_config_validation_clamps_negative_values() {
        let path = get_test_config_path("negative_values");
        cleanup_test_file(&path);

        // Manually write config with "negative" (actually minimum) values
        let content = r#"
            show_tray_icon = true
            show_notifications = true
            switch_key = "DELETE"
            input_timeout = 1
            interval = 1
            event_duration = 1
            worker_count = 0
            process_whitelist = []
            mappings = []
        "#;

        std::fs::write(&path, content).expect("Failed to write");
        let loaded = AppConfig::load_from_file(&path).expect("Failed to load");

        // Values should be clamped to minimums
        assert!(loaded.input_timeout >= 2);
        assert!(loaded.interval >= 5);
        assert!(loaded.event_duration >= 2);

        cleanup_test_file(&path);
    }

    #[test]
    fn test_config_deduplicates_process_whitelist() {
        // Test that duplicate processes are automatically removed when loading config
        let path = get_test_config_path("process_dedup");
        cleanup_test_file(&path);

        let content = r#"
            show_tray_icon = true
            show_notifications = true
            switch_key = "DELETE"
            input_timeout = 10
            interval = 5
            event_duration = 5
            worker_count = 0
            process_whitelist = ["chrome.exe", "notepad.exe", "chrome.exe", "firefox.exe", "notepad.exe"]
            mappings = []
        "#;

        std::fs::write(&path, content).expect("Failed to write test config");
        let loaded = AppConfig::load_from_file(&path).expect("Failed to load config");

        // Should have exactly 3 unique processes after deduplication
        assert_eq!(loaded.process_whitelist.len(), 3);
        assert!(loaded.process_whitelist.contains(&"chrome.exe".to_string()));
        assert!(
            loaded
                .process_whitelist
                .contains(&"notepad.exe".to_string())
        );
        assert!(
            loaded
                .process_whitelist
                .contains(&"firefox.exe".to_string())
        );

        cleanup_test_file(&path);
    }

    #[test]
    fn test_multiple_target_keys_single() {
        let mapping = 
            KeyMapping {
                sequence_text: String::new(),
            release_targets: Default::default(),
            trigger_key: "A".to_string(),
            target_keys: SmallVec::from_vec(vec!["B".to_string()]),
            interval: None,
            event_duration: None,
            turbo_enabled: true,
            move_speed: 5,
            double_tap_enabled: false,
            double_tap_gap_ms: default_double_tap_gap_ms(),
            run_enabled: false,
            run_threshold: 80,
            run_recheck: true,
            lock_enabled: false,

            note: String::new(),
        };

        assert_eq!(mapping.target_keys.len(), 1);
        assert_eq!(mapping.target_keys_display(), "B");
    }

    #[test]
    fn test_multiple_target_keys_multiple() {
        let mapping = 
            KeyMapping {
                sequence_text: String::new(),
            release_targets: Default::default(),
            trigger_key: "A".to_string(),
            target_keys: SmallVec::from_vec(vec!["MOUSE_UP".to_string(), "MOUSE_LEFT".to_string()]),
            interval: None,
            event_duration: None,
            turbo_enabled: true,
            move_speed: 10,            double_tap_enabled: false,
            double_tap_gap_ms: default_double_tap_gap_ms(),
            run_enabled: false,
            run_threshold: 80,
            run_recheck: true,
            lock_enabled: false,

            note: String::new(),
        };

        assert_eq!(mapping.target_keys.len(), 2);
        assert_eq!(mapping.target_keys_display(), "MOUSE_UP, MOUSE_LEFT");
    }

    #[test]
    fn test_multiple_target_keys_empty() {
        let mapping = 
            KeyMapping {
                sequence_text: String::new(),
            release_targets: Default::default(),
            trigger_key: "A".to_string(),
            target_keys: SmallVec::new(),
            interval: None,
            event_duration: None,
            turbo_enabled: true,
            move_speed: 10,            double_tap_enabled: false,
            double_tap_gap_ms: default_double_tap_gap_ms(),
            run_enabled: false,
            run_threshold: 80,
            run_recheck: true,
            lock_enabled: false,

            note: String::new(),
        };

        assert_eq!(mapping.target_keys.len(), 0);
        assert_eq!(mapping.target_keys_display(), "");
    }

    #[test]
    fn test_add_target_key() {
        let mut mapping = 
            KeyMapping {
                sequence_text: String::new(),
            release_targets: Default::default(),
            trigger_key: "A".to_string(),
            target_keys: SmallVec::from_vec(vec!["B".to_string()]),
            interval: None,
            event_duration: None,
            turbo_enabled: true,
            move_speed: 10,            double_tap_enabled: false,
            double_tap_gap_ms: default_double_tap_gap_ms(),
            run_enabled: false,
            run_threshold: 80,
            run_recheck: true,
            lock_enabled: false,

            note: String::new(),
        };

        mapping.add_target_key("C".to_string());
        assert_eq!(mapping.target_keys.len(), 2);
        assert_eq!(mapping.target_keys[1], "C");

        // ★v24.26 重复键保留 (序列语义): 再加 B = 第二次按 B;
        // 稳定排序把它排在原有 B 旁边 (B,B,C)
        mapping.add_target_key("B".to_string());
        assert_eq!(mapping.target_keys.len(), 3);
        assert_eq!(mapping.target_keys[1], "B");
        assert_eq!(mapping.target_keys[2], "C");
    }

    #[test]
    fn test_remove_target_key() {
        let mut mapping = 
            KeyMapping {
                sequence_text: String::new(),
            release_targets: Default::default(),
            trigger_key: "A".to_string(),
            target_keys: SmallVec::from_vec(vec![
                "B".to_string(),
                "C".to_string(),
                "D".to_string(),
            ]),
            interval: None,
            event_duration: None,
            turbo_enabled: true,
            move_speed: 10,            double_tap_enabled: false,
            double_tap_gap_ms: default_double_tap_gap_ms(),
            run_enabled: false,
            run_threshold: 80,
            run_recheck: true,
            lock_enabled: false,

            note: String::new(),
        };

        mapping.remove_target_key("C");
        assert_eq!(mapping.target_keys.len(), 2);
        assert_eq!(mapping.target_keys[0], "B");
        assert_eq!(mapping.target_keys[1], "D");
    }

    #[test]
    fn test_clear_target_keys() {
        let mut mapping = 
            KeyMapping {
                sequence_text: String::new(),
            release_targets: Default::default(),
            trigger_key: "A".to_string(),
            target_keys: SmallVec::from_vec(vec!["B".to_string(), "C".to_string()]),
            interval: None,
            event_duration: None,
            turbo_enabled: true,
            move_speed: 10,            double_tap_enabled: false,
            double_tap_gap_ms: default_double_tap_gap_ms(),
            run_enabled: false,
            run_threshold: 80,
            run_recheck: true,
            lock_enabled: false,

            note: String::new(),
        };

        mapping.clear_target_keys();
        assert_eq!(mapping.target_keys.len(), 0);
    }

    #[test]
    fn test_multiple_target_keys_serialization() {
        let path = get_test_config_path("multi_target_keys");
        cleanup_test_file(&path);

        let mut config = AppConfig::default();
        config.mappings = vec![
            
                KeyMapping {
                    sequence_text: String::new(),
                release_targets: Default::default(),
                trigger_key: "Q".to_string(),
                target_keys: SmallVec::from_vec(vec![
                    "MOUSE_UP".to_string(),
                    "MOUSE_LEFT".to_string(),
                ]),
                interval: Some(5),
                event_duration: None,
                turbo_enabled: true,
                move_speed: 10,                double_tap_enabled: false,
                double_tap_gap_ms: default_double_tap_gap_ms(),
                run_enabled: false,
                run_threshold: 80,
                run_recheck: true,
                lock_enabled: false,

                note: String::new(),
            },
            
                KeyMapping {
                    sequence_text: String::new(),
                release_targets: Default::default(),
                trigger_key: "E".to_string(),
                target_keys: SmallVec::from_vec(vec![
                    "MOUSE_UP".to_string(),
                    "MOUSE_RIGHT".to_string(),
                ]),
                interval: Some(5),
                event_duration: None,
                turbo_enabled: true,
                move_speed: 10,                double_tap_enabled: false,
                double_tap_gap_ms: default_double_tap_gap_ms(),
                run_enabled: false,
                run_threshold: 80,
                run_recheck: true,
                lock_enabled: false,

                note: String::new(),
            },
        ];

        config.save_to_file(&path).expect("Failed to save config");
        let loaded_config = AppConfig::load_from_file(&path).expect("Failed to load config");

        assert_eq!(loaded_config.mappings.len(), 2);
        assert_eq!(loaded_config.mappings[0].target_keys.len(), 2);
        assert_eq!(loaded_config.mappings[0].target_keys[0], "MOUSE_UP");
        assert_eq!(loaded_config.mappings[0].target_keys[1], "MOUSE_LEFT");
        assert_eq!(loaded_config.mappings[1].target_keys.len(), 2);
        assert_eq!(loaded_config.mappings[1].target_keys[0], "MOUSE_UP");
        assert_eq!(loaded_config.mappings[1].target_keys[1], "MOUSE_RIGHT");

        cleanup_test_file(&path);
    }

    #[test]
    fn test_smallvec_inline_capacity() {
        // Test that SmallVec uses inline storage for small collections
        let small_vec: SmallVec<[String; 4]> =
            SmallVec::from_vec(vec!["A".to_string(), "B".to_string(), "C".to_string()]);

        // Should be stored inline (capacity <= 4)
        assert_eq!(small_vec.len(), 3);
        assert!(small_vec.spilled() == false); // Not heap allocated

        let mut large_vec: SmallVec<[String; 4]> = SmallVec::new();
        for i in 0..6 {
            large_vec.push(format!("KEY_{}", i));
        }

        // Should spill to heap (capacity > 4)
        assert_eq!(large_vec.len(), 6);
        assert!(large_vec.spilled()); // Heap allocated
    }

    #[test]
    fn test_get_target_keys() {
        let mapping = 
            KeyMapping {
                sequence_text: String::new(),
            release_targets: Default::default(),
            trigger_key: "A".to_string(),
            target_keys: SmallVec::from_vec(vec!["B".to_string(), "C".to_string()]),
            interval: None,
            event_duration: None,
            turbo_enabled: true,
            move_speed: 10,            double_tap_enabled: false,
            double_tap_gap_ms: default_double_tap_gap_ms(),
            run_enabled: false,
            run_threshold: 80,
            run_recheck: true,
            lock_enabled: false,

            note: String::new(),
        };

        let keys = mapping.get_target_keys();
        assert_eq!(keys.len(), 2);
        assert_eq!(keys[0], "B");
        assert_eq!(keys[1], "C");
    }

    #[test]
    fn test_empty_target_keys_serialization() {
        let path = get_test_config_path("empty_target_keys");
        cleanup_test_file(&path);

        let mut config = AppConfig::default();
        config.mappings = vec![
            KeyMapping {
                sequence_text: String::new(),
            release_targets: Default::default(),
            trigger_key: "A".to_string(),
            target_keys: SmallVec::new(),
            interval: None,
            event_duration: None,
            turbo_enabled: true,
            move_speed: 10,            double_tap_enabled: false,
            double_tap_gap_ms: default_double_tap_gap_ms(),
            run_enabled: false,
            run_threshold: 80,
            run_recheck: true,
            lock_enabled: false,

            note: String::new(),
        }];

        config.save_to_file(&path).expect("Failed to save config");
        let loaded_config = AppConfig::load_from_file(&path).expect("Failed to load config");

        assert_eq!(loaded_config.mappings.len(), 1);
        assert_eq!(loaded_config.mappings[0].target_keys.len(), 0);

        cleanup_test_file(&path);
    }

    #[test]
    fn test_many_target_keys_serialization() {
        let path = get_test_config_path("many_target_keys");
        cleanup_test_file(&path);

        let mut config = AppConfig::default();
        config.mappings = vec![
            KeyMapping {
                sequence_text: String::new(),
            release_targets: Default::default(),
            trigger_key: "A".to_string(),
            target_keys: SmallVec::from_vec(vec![
                "1".to_string(),
                "2".to_string(),
                "3".to_string(),
                "4".to_string(),
                "5".to_string(),
                "6".to_string(),
            ]),
            interval: None,
            event_duration: None,
            turbo_enabled: true,
            move_speed: 10,            double_tap_enabled: false,
            double_tap_gap_ms: default_double_tap_gap_ms(),
            run_enabled: false,
            run_threshold: 80,
            run_recheck: true,
            lock_enabled: false,

            note: String::new(),
        }];

        config.save_to_file(&path).expect("Failed to save config");
        let loaded_config = AppConfig::load_from_file(&path).expect("Failed to load config");

        assert_eq!(loaded_config.mappings.len(), 1);
        assert_eq!(loaded_config.mappings[0].target_keys.len(), 6);
        assert_eq!(loaded_config.mappings[0].target_keys[5], "6");

        cleanup_test_file(&path);
    }

    /* ── ensure_act1_preset_position 回归 (修"ACT1 特供在列表末尾") ──
     * 旧版 ensure 是 push 到末尾并已持久化进 Vibration.toml; 位置修正
     * 提交只改了插入点, 对"已存在但错位"的残留条目永不搬动。 */

    /// 构造最小预设条目
    fn preset_named(name: &str) -> VibrationPreset {
        VibrationPreset {
            name: name.to_string(),
            params: [0; 60],
            item_lr: [0; 26],
            rank_lr: [0; 30],
            rank_type_gain: [0; 15],
            rank_level_gain: 0,
            rank_duration: 0,
            out_smooth: 0,
            user_modified: false,
        }
    }

    fn act1_builtin() -> VibrationPreset {
        default_vibration_presets()
            .into_iter()
            .find(|p| p.name == "ACT1 特供")
            .expect("内置预设表必须含 ACT1 特供")
    }

    #[test]
    fn act1_preset_missing_inserted_right_below_default() {
        let mut presets = vec![
            preset_named("默认"),
            preset_named("用户A"),
            preset_named("用户B"),
        ];
        assert!(ensure_act1_preset_position(&mut presets, true));
        assert_eq!(presets[1].name, "ACT1 特供", "应插在「默认」之下一位");
        assert_eq!(presets.len(), 4);
    }

    #[test]
    fn act1_preset_stale_end_position_is_moved_below_default() {
        /* 用户实际残留: 旧版 push 到末尾且已落盘 */
        let mut presets = vec![
            preset_named("默认"),
            preset_named("用户A"),
            preset_named("用户B"),
            act1_builtin(),
        ];
        assert!(
            ensure_act1_preset_position(&mut presets, true),
            "错位条目必须被搬移 (本测试即 bug 回归)"
        );
        assert_eq!(presets[1].name, "ACT1 特供", "应搬移到「默认」之下一位");
        assert_eq!(presets[0].name, "默认");
        assert_eq!(presets.len(), 4, "搬移不得增删条目");
    }

    #[test]
    fn act1_preset_already_correct_is_untouched() {
        let mut presets = vec![preset_named("默认"), act1_builtin(), preset_named("用户A")];
        assert!(!ensure_act1_preset_position(&mut presets, true));
        assert_eq!(presets[1].name, "ACT1 特供");
    }

    #[test]
    fn act1_preset_not_managed_when_not_legacy() {
        let mut presets = vec![preset_named("默认"), act1_builtin()];
        assert!(!ensure_act1_preset_position(&mut presets, false));
        assert_eq!(presets.len(), 2, "非 S1 路线由过滤器隐藏, 不增不删");

        let mut missing = vec![preset_named("默认")];
        assert!(!ensure_act1_preset_position(&mut missing, false));
        assert_eq!(missing.len(), 1, "非 S1 路线不插入");
    }

    #[test]
    fn act1_preset_inserted_top_when_no_default() {
        let mut presets = vec![preset_named("用户A")];
        assert!(ensure_act1_preset_position(&mut presets, true));
        assert_eq!(presets[0].name, "ACT1 特供", "无「默认」时置顶");
    }

    #[test]
    fn act1_stale_builtin_entry_values_are_healed() {
        /* 位置正确但值陈旧 (旧版持久化的快照 / 用户调乱): 自愈回内置值 */
        let mut stale = preset_named("ACT1 特供");
        stale.params[16] = 70;
        let mut presets = vec![preset_named("默认"), stale, preset_named("用户A")];
        assert!(
            ensure_act1_preset_position(&mut presets, true),
            "陈旧值应触发自愈"
        );
        assert_eq!(
            presets[1].params,
            act1_builtin().params,
            "值应回到内置 (点应用即回归)"
        );
    }

    #[test]
    fn act1_user_modified_entry_is_not_healed() {
        let mut mine = act1_builtin();
        mine.user_modified = true;
        mine.params[16] = 42;
        let mut presets = vec![preset_named("默认"), mine, preset_named("用户A")];
        assert!(!ensure_act1_preset_position(&mut presets, true));
        assert_eq!(presets[1].params[16], 42, "用户覆盖过的条目不得被自愈");
    }

    #[test]
    fn pick_preset_prefers_builtin_unless_user_modified() {
        let mut stale = act1_builtin();
        stale.user_modified = false;
        stale.params[16] = 1;
        let picked = pick_preset_for_apply(Some(&stale), "ACT1 特供").unwrap();
        assert_eq!(
            picked.params,
            act1_builtin().params,
            "未主动覆盖 → 用内置值 (回归默认)"
        );

        let mut mine = act1_builtin();
        mine.user_modified = true;
        mine.params[16] = 42;
        let picked = pick_preset_for_apply(Some(&mine), "ACT1 特供").unwrap();
        assert_eq!(picked.params[16], 42, "已主动覆盖 → 用户版本优先");

        let custom = preset_named("我的预设");
        let picked = pick_preset_for_apply(Some(&custom), "我的预设").unwrap();
        assert_eq!(picked.name, "我的预设", "自建预设照常使用");
        assert!(pick_preset_for_apply(None, "不存在的预设").is_none());
    }
}
