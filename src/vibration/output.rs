//! 统一震动出口仲裁 —— **纯逻辑模块**。
//!
//! 设计边界（重要）:
//! - 本文件不得引用 `crate::state` / `crate::xinput` / Windows，任何外部线程可直接
//!   `#[path = ".../vibration/output.rs"] mod output;` 引入做离线对照驱动。
//! - 实际写马达的包装（XInput sink + Mutex）在 `vibration/mod.rs` 的 `OutputArbiter`；
//!   本文件只保存可测状态机与纯函数。
//! - `audio_epoch` 与 `game_epoch` **完全独立**:
//!   * 音频 idle / 切源 / 音频配置变化只失效 audio，绝不清 game；
//!   * 游戏配置变化只失效 game，绝不清 audio，也绝不复活 stopped；
//!   * `stop()` 是永久停止（进程退出），之后只允许零输出且不再接受非零。
//! - D 模式逐块 `force=true`（重复值也发）；普通 game tick 在 D 下贡献未变直接
//!   suppressed（不补发 D 末值）。ABC 的 game 不抑制，交给低层 250ms 刷新保活。
//!
//! 锁纪律由包装层保证: 本模块的 `submit_*` 必须在同一把锁内完成
//! 校验 → 记录贡献 → max → 发送决策 → sink.write，模块本身不做任何阻塞操作。

/// 输出批次代号。每次音频源/配置/设备边界 +1；旧批次提交直接拒绝。
pub type Epoch = u64;

/// 一次马达输出帧（左右各 0..=65535）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Contribution {
    pub left: u16,
    pub right: u16,
}

impl Contribution {
    pub const ZERO: Self = Self { left: 0, right: 0 };

    #[inline]
    pub fn is_zero(self) -> bool {
        self.left == 0 && self.right == 0
    }

    #[inline]
    pub fn max_with(self, other: Self) -> Self {
        Self {
            left: self.left.max(other.left),
            right: self.right.max(other.right),
        }
    }
}

/// 低层实际写出接口（生产 = XInput 第一可用槽；测试 = 记录式）。
///
/// 返回值 = 同步写入成功或异步 writer 接收。不能以此推断物理设备的实际反馈。
pub trait OutputSink: Send + Sync {
    /// `force=true` 必须绕过所有去重真正写一次（D 每块、含重复值，包括零块）。
    fn write(&self, frame: Contribution, force: bool) -> bool;

    /// 退出/永久停止时的“释放自己最后写入的槽”。默认实现等于强写零
    /// （测试 recording sink 能记录到真实清理）；生产实现会覆盖为
    /// `send_vibration_force_zero`，只释放本进程最后写过的非零槽。
    fn release(&self) -> bool {
        self.write(Contribution::ZERO, true)
    }

    /// 永久停止时在仲裁锁外完成异步清理。
    fn finish(&self) {}
}

/// 提交来源。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubmitKind {
    Audio,
    Game,
}

/// 单次提交结果（供测试断言 / 诊断）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubmitOutcome {
    /// 已调用 sink 且成功写出。
    Sent,
    /// 被策略抑制（重复值 / 无设备 / 低层去重）。
    Suppressed,
    /// 提交代号落后于当前 epoch（配置/模式/设备边界后的旧批次）。
    RejectedEpoch,
    /// 已永久停止，任何提交都不再放行。
    Stopped,
}

/// 低层非零输出的周期刷新间隔 ms（与 core::XINPUT_REFRESH_MS 同口径）。
pub const DEFAULT_REFRESH_MS: u64 = 250;

/// 纯发送决策（与 core 写入去重同语义，额外支持 force）。
///
/// - `last=None`: 从未写过；目标非零才写（空闲期一个字节都不写）；
/// - 与上次相同: 非零且到达刷新间隔才补写；目标全零时仅在“释放”那一次写；
/// - 与上次不同: 写。
pub fn should_send(
    last: Option<Contribution>,
    next: Contribution,
    force: bool,
    elapsed_ms: u64,
    refresh_ms: u64,
) -> bool {
    if force {
        return true;
    }
    match last {
        None => !next.is_zero(),
        Some(prev) => {
            if next == prev {
                if next.is_zero() {
                    false
                } else {
                    elapsed_ms >= refresh_ms
                }
            } else {
                true
            }
        }
    }
}

/// ★混合模式纯合成函数 (DLL 门控 + 音频优先 + DLL 接收强度滑杆)。
///
/// 规则 (用户拍板):
/// - **门控**: `game` 两路都为 0 → 输出恒为 0。音频绝不单独触发震动;
/// - **优先级**: `blend_pct = 0` (默认) 时输出 = 音频 (音频绝对优先, 不吃 DLL 强度);
///   `blend_pct = 100` 时输出 = DLL (纯 DLL); 中间按百分比线性混合;
/// - **严格同期**: 不做拖尾 —— 门控只看当前帧 game 是否为零, game 一停立刻归零。
///
/// `blend_pct` 会被 clamp 到 0..=100。左右马达独立按同一比例混合。
pub fn mix_hybrid(audio: Contribution, game: Contribution, blend_pct: u32) -> Contribution {
    if game.is_zero() {
        return Contribution::ZERO;
    }
    if blend_pct == 0 {
        return audio;
    }
    if blend_pct >= 100 {
        return game;
    }
    let t = blend_pct as f32 / 100.0;
    Contribution {
        left: ((audio.left as f32 * (1.0 - t)) + (game.left as f32 * t)).clamp(0.0, 65535.0) as u16,
        right: ((audio.right as f32 * (1.0 - t)) + (game.right as f32 * t)).clamp(0.0, 65535.0) as u16,
    }
}

/// ★R2.22 综合最终输出强度 % (0..=150, 默认 100): 对合成后的最终帧整体缩放。
///
/// 含义 = 音频震动与 DLL 震动混合（相加）之后的最终输出强度；100 原样返回。
/// 左右马达独立按同一比例缩放，结果截断到 0..=65535。
pub fn apply_output_gain(frame: Contribution, gain_pct: u32) -> Contribution {
    let pct = gain_pct.min(150);
    if pct == 100 {
        return frame;
    }
    let g = pct as f32 / 100.0;
    Contribution {
        left: (frame.left as f32 * g).clamp(0.0, 65535.0) as u16,
        right: (frame.right as f32 * g).clamp(0.0, 65535.0) as u16,
    }
}

/// 纯仲裁状态。`OutputArbiter` 用 Mutex 包住它；离线驱动可直接构造。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutputState {
    pub audio_epoch: Epoch,
    pub game_epoch: Epoch,
    pub stopped: bool,
    /// 最近一次音频贡献（未混音）。
    pub audio: Contribution,
    /// 最近一次游戏贡献（未混音）。
    pub game: Contribution,
    /// 最近一次真正写出的合成帧。
    pub last_sent: Option<Contribution>,
    /// 最近一次真正写出的时刻（调用方时基, ms）。
    pub last_sent_at_ms: u64,
    /// ★混合模式开关 (DLL 事件门控 + 音频塑形)。关 = 走原 max 合成, 行为逐字节不变。
    pub hybrid_enabled: bool,
    /// ★DLL 震动接收强度 % (0..=100): 0=纯音频优先, 100=纯 DLL。仅 hybrid 下生效。
    pub dll_blend_pct: u32,
    /// ★R2.22 综合最终输出强度 % (0..=150, 默认 100): 对合成后的最终帧整体缩放。
    pub smart_gain_pct: u32,
}

impl Default for OutputState {
    fn default() -> Self {
        Self::new()
    }
}

impl OutputState {
    pub const fn new() -> Self {
        Self {
            audio_epoch: 0,
            game_epoch: 0,
            stopped: false,
            audio: Contribution::ZERO,
            game: Contribution::ZERO,
            last_sent: None,
            last_sent_at_ms: 0,
            hybrid_enabled: false,
            dll_blend_pct: 0,
            smart_gain_pct: 100,
        }
    }

    /// 保留最后成功写出的电平。策略切换后若新值为零，dispatch 必须能发一次停震。
    pub fn set_hybrid(&mut self, enabled: bool, dll_blend_pct: u32, smart_gain_pct: u32) {
        self.hybrid_enabled = enabled;
        self.dll_blend_pct = dll_blend_pct.clamp(0, 100);
        self.smart_gain_pct = smart_gain_pct.clamp(0, 150);
    }

    /// 音频边界: 只失效/清空 audio，**不碰 game、不碰 stopped**。
    /// 返回新 epoch；调用方用它提交后续音频块。
    pub fn begin_audio_epoch(&mut self) -> Epoch {
        self.audio_epoch = self.audio_epoch.wrapping_add(1);
        self.audio = Contribution::ZERO;
        self.audio_epoch
    }

    /// 游戏边界: 只失效/清空 game，**不碰 audio、不碰 stopped**。
    pub fn begin_game_epoch(&mut self) -> Epoch {
        self.game_epoch = self.game_epoch.wrapping_add(1);
        self.game = Contribution::ZERO;
        self.game_epoch
    }

    /// 永久停止（进程退出）: 两个 epoch 同时前移并清空贡献。
    /// 之后任何提交都返回 [`SubmitOutcome::Stopped`]；没有“恢复”方法。
    pub fn stop(&mut self) {
        self.stopped = true;
        self.audio_epoch = self.audio_epoch.wrapping_add(1);
        self.game_epoch = self.game_epoch.wrapping_add(1);
        self.audio = Contribution::ZERO;
        self.game = Contribution::ZERO;
    }

    #[inline]
    pub fn current_audio_epoch(&self) -> Epoch {
        self.audio_epoch
    }

    #[inline]
    pub fn current_game_epoch(&self) -> Epoch {
        self.game_epoch
    }

    /// 外部直写马达后调用: 上层缓存不再代表硬件真实状态，下一次必须重发。
    /// 只清“上次发送”记录，不动 audio/game 贡献与 epoch。
    pub fn forget_last_sent(&mut self) {
        self.last_sent = None;
        self.last_sent_at_ms = 0;
    }

    /// 音频提交。D 每块 `force=true`；A/B/C `force=false` 走 250ms 低层刷新。
    ///
    /// 返回值:
    /// - `RejectedEpoch`: `epoch != audio_epoch`（配置/模式/设备边界后的旧块）；
    /// - `Stopped`: 已永久停止；
    /// - `Sent` / `Suppressed`: 记录贡献后按合成帧决策。
    pub fn submit_audio(
        &mut self,
        epoch: Epoch,
        value: Contribution,
        force: bool,
        now_ms: u64,
        refresh_ms: u64,
        sink: &dyn OutputSink,
    ) -> SubmitOutcome {
        if self.stopped {
            return SubmitOutcome::Stopped;
        }
        if epoch != self.audio_epoch {
            return SubmitOutcome::RejectedEpoch;
        }
        self.audio = value;
        // 混合门控只取消强制重发。刚从有震动变成零时仍需写出一次，失败后允许重试。
        let force = force && !(self.hybrid_enabled && self.mixed_level().is_zero());
        self.dispatch(force, now_ms, refresh_ms, sink)
    }

    /// 音频边界: 同锁内推进 epoch、清 audio，并立即把新的 max(game) 发出去。
    /// 若 sink 写失败，`last_sent` 不变，下一次提交会重试。
    pub fn invalidate_audio(
        &mut self,
        now_ms: u64,
        refresh_ms: u64,
        sink: &dyn OutputSink,
    ) -> Epoch {
        let epoch = self.begin_audio_epoch();
        self.dispatch(false, now_ms, refresh_ms, sink);
        epoch
    }

    /// 游戏边界: 同锁内推进 epoch、清 game，并立即把新的 max(audio) 发出去。
    /// 不触碰 audio 与 stopped。
    pub fn invalidate_game(
        &mut self,
        now_ms: u64,
        refresh_ms: u64,
        sink: &dyn OutputSink,
    ) -> Epoch {
        let epoch = self.begin_game_epoch();
        self.dispatch(false, now_ms, refresh_ms, sink);
        epoch
    }

    /// 永久停止 + 经 sink 的 release 清理（测试记录、生产只释放自己最后槽）。
    pub fn stop_and_flush(&mut self, _now_ms: u64, sink: &dyn OutputSink) {
        self.stop();
        sink.release();
    }

    /// 游戏提交（未混音）。
    ///
    /// `suppress_unchanged`: **只有 D 模式传 true** —— 贡献未变且非 force 时不补发
    /// （避免普通 15ms tick 把 D 末值当游戏值反复刷出）。ABC 传 false，交给低层
    /// 250ms 刷新保持马达通电（否则相同 game 会被永久抑制）。
    pub fn submit_game(
        &mut self,
        epoch: Epoch,
        value: Contribution,
        force: bool,
        suppress_unchanged: bool,
        now_ms: u64,
        refresh_ms: u64,
        sink: &dyn OutputSink,
    ) -> SubmitOutcome {
        if self.stopped {
            return SubmitOutcome::Stopped;
        }
        if epoch != self.game_epoch {
            return SubmitOutcome::RejectedEpoch;
        }
        let unchanged = value == self.game;
        self.game = value;
        if unchanged && suppress_unchanged && !force {
            return SubmitOutcome::Suppressed;
        }
        self.dispatch(force, now_ms, refresh_ms, sink)
    }

    pub(crate) fn mixed_level(&self) -> Contribution {
        if self.hybrid_enabled {
            mix_hybrid(self.audio, self.game, self.dll_blend_pct)
        } else {
            self.audio.max_with(self.game)
        }
    }

    /// 把当前贡献合成并按 `should_send` 决策后实际写出。
    pub(crate) fn dispatch(
        &mut self,
        force: bool,
        now_ms: u64,
        refresh_ms: u64,
        sink: &dyn OutputSink,
    ) -> SubmitOutcome {
        /* stop 之后的配置边界/invalidate 绝不能借 dispatch 再发普通输出；
         * 停止清理只走 `stop_and_flush` 的 sink.release()。 */
        if self.stopped {
            return SubmitOutcome::Stopped;
        }
        /* ★混合模式: DLL 事件门控 + 音频塑形 + DLL 接收强度滑杆;
         * 关闭时走原 max 合成 —— 老行为逐字节不变。 */
        let mixed = self.mixed_level();
        /* ★R2.22 DFO智能震动「全局震动强度」: 混合/合成后的最终帧整体缩放。 */
        let frame = apply_output_gain(mixed, self.smart_gain_pct);
        let elapsed = now_ms.saturating_sub(self.last_sent_at_ms);
        if !should_send(self.last_sent, frame, force, elapsed, refresh_ms) {
            return SubmitOutcome::Suppressed;
        }
        if sink.write(frame, force) {
            self.last_sent = Some(frame);
            self.last_sent_at_ms = now_ms;
            SubmitOutcome::Sent
        } else {
            SubmitOutcome::Suppressed
        }
    }
}

/// D 生产倍率链 —— 原始 level (0..1) 只乘一次:
/// `master% * low/high% * motorL/R% * 65535`，clamp 后转 u16。
///
/// 该函数是生产 `finish_tick` 的唯一倍率实现；离线驱动必须调用它做对照，
/// 不得复制公式。
pub fn scale_d_output(
    raw_l: f32,
    raw_r: f32,
    master_pct: u32,
    low_pct: u32,
    high_pct: u32,
    motor_l_pct: u32,
    motor_r_pct: u32,
) -> Contribution {
    let master = master_pct as f32 / 100.0;
    let low = low_pct as f32 / 100.0;
    let high = high_pct as f32 / 100.0;
    let ml = motor_l_pct as f32 / 100.0;
    let mr = motor_r_pct as f32 / 100.0;
    let l = (raw_l * master * low).clamp(0.0, 1.0) * ml * 65535.0;
    let r = (raw_r * master * high).clamp(0.0, 1.0) * mr * 65535.0;
    Contribution {
        left: l.clamp(0.0, 65535.0) as u16,
        right: r.clamp(0.0, 65535.0) as u16,
    }
}

/// 占空比保护阈值/窗口（与历史常量一致）。
pub const DUTY_HIGH: f32 = 0.85;
pub const DUTY_WINDOW_MS: u64 = 10_000;
pub const DUTY_COOLDOWN_MS: u64 = 5_000;
pub const DUTY_CAP: f32 = 0.60;

/// 占空比保护纯状态机（D 每块发送前调用；A/B/C 保持原规则）。
///
/// `last_cap_started_ms = None` 表示从未触发限幅 —— 旧实现用 `0` 当哨兵，
/// 当调用方时钟从 0 附近起算时前 5 秒会被误判为“正在限幅”（单脉冲被乘 0.6）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DutyGuard {
    high_since_ms: Option<u64>,
    last_cap_started_ms: Option<u64>,
    logged: bool,
}

impl DutyGuard {
    pub fn new() -> Self {
        Self::default()
    }

    fn in_cap(&self, now_ms: u64) -> bool {
        matches!(self.last_cap_started_ms, Some(start)
            if now_ms.saturating_sub(start) < DUTY_COOLDOWN_MS)
    }

    /// 输入本块目标输出，返回保护后的输出。`now_ms` 单调毫秒。
    pub fn apply(&mut self, now_ms: u64, input: Contribution) -> Contribution {
        let high = input.left as f32 / 65535.0 > DUTY_HIGH
            || input.right as f32 / 65535.0 > DUTY_HIGH;
        let capped = self.in_cap(now_ms);
        if high {
            if self.high_since_ms.is_none() {
                self.high_since_ms = Some(now_ms);
            }
        } else if !capped {
            /* 限幅期间输出本身低于 85%，不能当成“恢复正常”清掉限幅计时。 */
            self.high_since_ms = None;
            self.logged = false;
        }
        if let Some(since) = self.high_since_ms {
            let high_for = now_ms.saturating_sub(since);
            let since_last_cap = match self.last_cap_started_ms {
                Some(start) => now_ms.saturating_sub(start),
                None => u64::MAX,
            };
            if high_for >= DUTY_WINDOW_MS && since_last_cap >= DUTY_COOLDOWN_MS {
                self.last_cap_started_ms = Some(now_ms);
                self.high_since_ms = Some(now_ms);
            }
        }
        if self.in_cap(now_ms) {
            Contribution {
                left: (input.left as f32 * DUTY_CAP) as u16,
                right: (input.right as f32 * DUTY_CAP) as u16,
            }
        } else {
            input
        }
    }

    /// 是否正在限幅（调用方可据此记一行日志，日志在锁外）。
    pub fn is_capped(&self, now_ms: u64) -> bool {
        self.in_cap(now_ms)
    }

    /// 本次限幅是否已经记过日志（防止每块刷屏）。
    pub fn take_log_once(&mut self) -> bool {
        if self.logged {
            false
        } else {
            self.logged = true;
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    struct RecordingSink {
        rows: Mutex<Vec<(Contribution, bool)>>,
    }

    impl OutputSink for RecordingSink {
        fn write(&self, frame: Contribution, force: bool) -> bool {
            self.rows.lock().unwrap().push((frame, force));
            true
        }
    }

    impl RecordingSink {
        fn rows(&self) -> Vec<(Contribution, bool)> {
            self.rows.lock().unwrap().clone()
        }
    }

    fn c(l: u16, r: u16) -> Contribution {
        Contribution { left: l, right: r }
    }

    #[test]
    fn force_repeats_are_all_written() {
        let sink = RecordingSink::default();
        let mut s = OutputState::new();
        let e = s.begin_audio_epoch();
        for v in [46260, 46260, 21331] {
            assert_eq!(
                s.submit_audio(e, c(v, v), true, 0, DEFAULT_REFRESH_MS, &sink),
                SubmitOutcome::Sent
            );
        }
        assert_eq!(sink.rows(), vec![(c(46260, 46260), true), (c(46260, 46260), true), (c(21331, 21331), true)]);
    }

    #[test]
    fn non_force_duplicate_is_refreshed_only_after_interval() {
        let sink = RecordingSink::default();
        let mut s = OutputState::new();
        let e = s.begin_audio_epoch();
        assert_eq!(s.submit_audio(e, c(100, 100), false, 0, DEFAULT_REFRESH_MS, &sink), SubmitOutcome::Sent);
        assert_eq!(s.submit_audio(e, c(100, 100), false, 10, DEFAULT_REFRESH_MS, &sink), SubmitOutcome::Suppressed);
        assert_eq!(s.submit_audio(e, c(100, 100), false, 250, DEFAULT_REFRESH_MS, &sink), SubmitOutcome::Sent);
        assert_eq!(sink.rows().len(), 2);
    }

    #[test]
    fn audio_epoch_does_not_clear_game_and_vice_versa() {
        let sink = RecordingSink::default();
        let mut s = OutputState::new();
        let _ae = s.begin_audio_epoch();
        let ge = s.begin_game_epoch();
        assert_eq!(s.submit_game(ge, c(300, 0), true, true, 0, DEFAULT_REFRESH_MS, &sink), SubmitOutcome::Sent);
        let _ae2 = s.begin_audio_epoch();
        assert_eq!(s.game, c(300, 0), "音频边界不得清 game");
        /* 音频 epoch 前移不影响 game epoch：同一 ge 仍有效（值未变被 D 策略抑制）。 */
        assert_eq!(
            s.submit_game(ge, c(300, 0), false, true, 1, DEFAULT_REFRESH_MS, &sink),
            SubmitOutcome::Suppressed
        );
        let ge2 = s.begin_game_epoch();
        assert_eq!(s.audio, Contribution::ZERO);
        assert_eq!(
            s.submit_game(ge, c(1, 1), true, true, 2, DEFAULT_REFRESH_MS, &sink),
            SubmitOutcome::RejectedEpoch,
            "旧 game epoch 必须被拒绝"
        );
        assert_eq!(
            s.submit_game(ge2, c(1, 1), true, true, 2, DEFAULT_REFRESH_MS, &sink),
            SubmitOutcome::Sent
        );
    }

    #[test]
    fn game_config_update_does_not_clear_audio_or_revive_stop() {
        let sink = RecordingSink::default();
        let mut s = OutputState::new();
        let ae = s.begin_audio_epoch();
        assert_eq!(s.submit_audio(ae, c(500, 0), true, 0, DEFAULT_REFRESH_MS, &sink), SubmitOutcome::Sent);
        let ge = s.begin_game_epoch();
        assert_eq!(s.audio, c(500, 0), "游戏边界不得清 audio");
        s.stop();
        assert_eq!(s.submit_game(ge, c(1, 1), true, true, 1, DEFAULT_REFRESH_MS, &sink), SubmitOutcome::Stopped);
        assert_eq!(s.begin_game_epoch(), s.game_epoch, "game epoch 仍前移, 但不复活 stopped");
        assert_eq!(s.submit_audio(ae, c(2, 2), true, 2, DEFAULT_REFRESH_MS, &sink), SubmitOutcome::Stopped);
    }

    #[test]
    fn d_unchanged_game_suppressed_abc_not_suppressed() {
        let sink = RecordingSink::default();
        let mut s = OutputState::new();
        let ge = s.begin_game_epoch();
        assert_eq!(s.submit_game(ge, c(200, 200), true, true, 0, DEFAULT_REFRESH_MS, &sink), SubmitOutcome::Sent);
        assert_eq!(s.submit_game(ge, c(200, 200), false, true, 15, DEFAULT_REFRESH_MS, &sink), SubmitOutcome::Suppressed);
        // ABC: 不抑制; 15ms 未到刷新 → 低层 Suppressed; 250ms → 补发
        assert_eq!(s.submit_game(ge, c(200, 200), false, false, 30, DEFAULT_REFRESH_MS, &sink), SubmitOutcome::Suppressed);
        assert_eq!(s.submit_game(ge, c(200, 200), false, false, 280, DEFAULT_REFRESH_MS, &sink), SubmitOutcome::Sent);
    }

    #[test]
    fn scale_multiplies_once_and_clamps() {
        assert_eq!(scale_d_output(1.0, 1.0, 100, 100, 100, 100, 100), c(65535, 65535));
        assert_eq!(scale_d_output(0.5, 0.5, 100, 100, 100, 100, 100), c(32767, 32767));
        assert_eq!(scale_d_output(2.0, -1.0, 100, 100, 100, 100, 100), c(65535, 0));
        assert_eq!(scale_d_output(0.5, 0.5, 50, 100, 100, 50, 100), c(8191, 16383));
    }

    #[test]
    fn duty_guard_caps_after_10s_and_releases_after_5s() {
        let mut g = DutyGuard::new();
        let hot = c(60000, 60000);
        for t in (0..10_000).step_by(100) {
            assert_eq!(g.apply(t, hot), hot);
        }
        assert_eq!(g.apply(10_000, hot), c(36000, 36000));
        assert_eq!(g.apply(14_999, hot), c(36000, 36000));
        assert_eq!(g.apply(15_000, hot), hot);
        assert_eq!(g.apply(15_100, hot), hot);
    }
}


#[cfg(test)]
mod hybrid_tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    struct RecordingSink {
        rows: Mutex<Vec<(Contribution, bool)>>,
    }
    impl OutputSink for RecordingSink {
        fn write(&self, frame: Contribution, force: bool) -> bool {
            self.rows.lock().unwrap().push((frame, force));
            true
        }
    }
    impl RecordingSink {
        fn rows(&self) -> Vec<(Contribution, bool)> {
            self.rows.lock().unwrap().clone()
        }
    }
    fn c(l: u16, r: u16) -> Contribution {
        Contribution { left: l, right: r }
    }

    /// 规则一: DLL 事件(g game)为零 → 音频绝不单独触发, 输出恒零。
    #[test]
    fn audio_never_triggers_without_game() {
        for blend in [0, 25, 50, 100] {
            assert_eq!(mix_hybrid(c(50000, 40000), Contribution::ZERO, blend), Contribution::ZERO);
        }
    }

    /// 规则二: 两端 —— 默认0%=纯音频优先; 100%=纯DLL。
    #[test]
    fn blend_endpoints() {
        let (a, g) = (c(20000, 30000), c(60000, 10000));
        assert_eq!(mix_hybrid(a, g, 0), a, "0% 应完全用音频");
        assert_eq!(mix_hybrid(a, g, 100), g, "100% 应完全用DLL");
    }

    /// 中间比例: 50% 线性混合, 左右独立。
    #[test]
    fn blend_middle_is_linear() {
        let (a, g) = (c(20000, 40000), c(60000, 20000));
        assert_eq!(mix_hybrid(a, g, 50), c(40000, 30000));
        assert_eq!(mix_hybrid(a, g, 25), c(30000, 35000));
    }

    /// blend 越界被钳制。
    #[test]
    fn blend_clamps() {
        let (a, g) = (c(1000, 1000), c(5000, 5000));
        assert_eq!(mix_hybrid(a, g, 200), g);
        assert_eq!(mix_hybrid(a, g, 0), a);
    }

    /// ★R2.22 综合最终输出强度: 对合成后的最终帧整体缩放, 100 = 原样。
    #[test]
    fn output_gain_scales_final_frame() {
        let f = c(40000, 20000);
        assert_eq!(apply_output_gain(f, 100), f, "100% 必须原样");
        assert_eq!(apply_output_gain(f, 50), c(20000, 10000), "50% 整体减半");
        assert_eq!(apply_output_gain(f, 0), Contribution::ZERO, "0% 不震");
        assert_eq!(apply_output_gain(c(60000, 60000), 150), c(65535, 65535), "150% 截断到满量程");
        assert_eq!(apply_output_gain(f, 999), apply_output_gain(f, 150), "越界钳到 150");
    }

    /// 仲裁状态: hybrid 关闭走 max(老行为); 开启且 game=0 时音频被门控为零。
    #[test]
    fn dispatch_hybrid_gates_audio() {
        let sink = RecordingSink::default();
        let mut s = OutputState::new();
        let ae = s.begin_audio_epoch();
        let ge = s.begin_game_epoch();
        // 关 hybrid: 音频单独可写 (老行为)
        assert_eq!(s.submit_audio(ae, c(30000, 30000), true, 0, DEFAULT_REFRESH_MS, &sink), SubmitOutcome::Sent);
        // 与生产 set_hybrid 一样立即重算并停震，后续的连续零不重发。
        s.set_hybrid(true, 0, 100);
        assert_eq!(s.dispatch(false, 1, DEFAULT_REFRESH_MS, &sink), SubmitOutcome::Sent);
        assert_eq!(sink.rows().last().unwrap().0, Contribution::ZERO);
        let n = sink.rows().len();
        assert_eq!(s.submit_audio(ae, c(30000, 30000), true, 1, DEFAULT_REFRESH_MS, &sink), SubmitOutcome::Suppressed);
        assert_eq!(sink.rows().len(), n, "混合模式 game=0 时音频不得写出");
        // game 有事件: 0% 用音频强度写出
        assert_eq!(s.submit_game(ge, c(1000, 1000), true, false, 2, DEFAULT_REFRESH_MS, &sink), SubmitOutcome::Sent);
        assert_eq!(sink.rows().last().unwrap().0, c(30000, 30000), "0% 应输出音频强度");
    }

    #[test]
    fn returning_from_cinema_with_a_game_event_sends_one_stop() {
        let sink = RecordingSink::default();
        let mut s = OutputState::new();
        let ge = s.begin_game_epoch();
        let ae = s.begin_audio_epoch();
        s.submit_game(ge, c(1500, 300), false, false, 0, DEFAULT_REFRESH_MS, &sink);
        s.submit_audio(ae, c(21000, 32000), false, 1, DEFAULT_REFRESH_MS, &sink);
        let next = s.invalidate_audio(2, DEFAULT_REFRESH_MS, &sink);
        assert_eq!(sink.rows().last().unwrap().0, c(1500, 300));
        s.set_hybrid(true, 0, 100);
        assert_eq!(s.dispatch(false, 3, DEFAULT_REFRESH_MS, &sink), SubmitOutcome::Sent);
        assert_eq!(sink.rows().last().unwrap().0, Contribution::ZERO);
        assert_eq!(s.submit_audio(next, Contribution::ZERO, true, 4, DEFAULT_REFRESH_MS, &sink), SubmitOutcome::Suppressed);
        // 游戏事件仍在，纯音频的下一次停震同样要能穿过混合门控。
        s.submit_audio(next, c(0, 901), true, 5, DEFAULT_REFRESH_MS, &sink);
        assert_eq!(s.submit_audio(next, Contribution::ZERO, true, 6, DEFAULT_REFRESH_MS, &sink), SubmitOutcome::Sent);
        assert_eq!(sink.rows().last().unwrap().0, Contribution::ZERO);
    }

    /// ★R2.22 DFO智能震动「全局震动强度」生效：合成后的最终帧再整体缩放写出。
    #[test]
    fn dispatch_applies_smart_output_gain() {
        let sink = RecordingSink::default();
        let mut s = OutputState::new();
        s.audio = c(30000, 10000);
        s.game = c(1000, 1000);
        // 混合 0% = 纯音频 (30000,10000)，综合强度 50% -> (15000,5000)
        s.set_hybrid(true, 0, 50);
        assert_eq!(s.dispatch(true, 1, DEFAULT_REFRESH_MS, &sink), SubmitOutcome::Sent);
        assert_eq!(sink.rows().last().unwrap().0, c(15000, 5000));
        // 混合 30% -> (30000*.7+1000*.3=21300, 10000*.7+1000*.3=7300)，综合 50% -> (10650,3650)
        s.set_hybrid(true, 30, 50);
        assert_eq!(s.dispatch(true, 2, DEFAULT_REFRESH_MS, &sink), SubmitOutcome::Sent);
        assert_eq!(sink.rows().last().unwrap().0, c(10650, 3650));
    }
}
