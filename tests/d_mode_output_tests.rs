//! D 模式全生产发送路径集成测试。
//!
//! 覆盖: D 逐块回调 → 生产倍率 `scale_d_output` → 占空比 `DutyGuard` →
//! `AudioHapState` 统一仲裁（注入记录式 sink）→ 发送决策。
//!
//! 不复制 D 算法/倍率公式：所有数值都来自生产可复用函数；sink 记录的是
//! 仲裁真正调用 `OutputSink::write` 的行，而不是 DMode 返回值。

use std::sync::{Arc, Mutex};

use sorahk::audio_haptics::d_mode::{params_for_engine, DMode};
use sorahk::audio_haptics::mapping::{EngineParams, Preset, XBOX_PRESETS};
use sorahk::state::audio_state::{
    AudioHapState, AUDIO_ALGO_D, AUDIO_STATUS_OFF, AUDIO_STATUS_RUNNING,
};
use sorahk::vibration::output::{
    scale_d_output, Contribution, DutyGuard, OutputSink, OutputState, SubmitOutcome,
    DEFAULT_REFRESH_MS,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Row {
    left: u16,
    right: u16,
    force: bool,
}

#[derive(Clone, Default)]
struct RecordingSink {
    rows: Arc<Mutex<Vec<Row>>>,
}

impl RecordingSink {
    fn rows(&self) -> Vec<Row> {
        self.rows.lock().unwrap().clone()
    }
}

impl OutputSink for RecordingSink {
    fn write(&self, frame: Contribution, force: bool) -> bool {
        self.rows.lock().unwrap().push(Row {
            left: frame.left,
            right: frame.right,
            force,
        });
        true
    }
}

fn c(left: u16, right: u16) -> Contribution {
    Contribution { left, right }
}

fn preset_params(p: &Preset) -> EngineParams {
    EngineParams {
        master: p.master_gain_pct,
        low: p.low_gain_pct,
        high: p.high_gain_pct,
        cinema_low_gain: sorahk::config::DEFAULT_CINEMA_LOW_GAIN_PCT,
        cinema_mid_gain: sorahk::config::DEFAULT_CINEMA_MID_GAIN_PCT,
        cinema_high_gain: sorahk::config::DEFAULT_CINEMA_HIGH_GAIN_PCT,
        punch_pct: p.punch_pct,
        mask_threshold: p.mask_threshold,
        adaptive_threshold: p.adaptive_threshold,
        auto_profile: p.auto_profile,
        music_mask_pct: p.music_mask_pct,
        quiet_mask: p.quiet_mask,
        rhythm_pct: p.rhythm_pct,
        texture_pct: p.texture_pct,
        attack_pct: p.attack_pct,
        release_pct: p.release_pct,
        dead_zone_pct: p.dead_zone_pct,
        map_max: p.map_max,
        dual_motor: p.dual_motor,
        vocal_only: p.vocal_only,
        bass_high_hz: p.bass_high_hz,
        vocal_low_hz: p.vocal_low_hz,
        vocal_high_hz: p.vocal_high_hz,
        calibrate_until_ms: 0,
        smart_enabled: false,
        smart_strength: 70,
        smart_duration: 70,
        algorithm_mode: AUDIO_ALGO_D,
        d_profile_id: 0,
        d_profile_revision: 1,
        c_upgrade: 70,
        c_sustain_suppress: 90,
        c_bgm_filter: true,
    }
}

fn pcm(n: usize, l: f32, r: f32) -> Vec<f32> {
    (0..n).flat_map(|_| [l, r]).collect()
}

fn audio_state_with_sink(sink: &RecordingSink) -> AudioHapState {
    let mut ah = AudioHapState::default();
    ah.set_output_sink(Box::new(sink.clone()));
    let mut cfg = sorahk::config::AudioHapticsConfig::default();
    cfg.enabled = true;
    cfg.audio_algorithm_mode = Some("d".into());
    ah.apply_config(&cfg);
    ah
}

/// D 强制逐块包括“零值重复块”也必须真正发送（生产 sink 不去重）。
#[test]
fn force_zero_blocks_all_sent() {
    let sink = RecordingSink::default();
    let ah = audio_state_with_sink(&sink);
    let epoch = ah.audio_output_epoch();
    let token = ah.audio_config_token();
    let motor = ah.motor_config_token();
    for _ in 0..3 {
        assert_eq!(
            ah.submit_audio_block_checked(epoch, c(0, 0), true, token, motor),
            SubmitOutcome::Sent
        );
    }
    assert_eq!(
        sink.rows(),
        vec![
            Row { left: 0, right: 0, force: true },
            Row { left: 0, right: 0, force: true },
            Row { left: 0, right: 0, force: true },
        ]
    );
}

/// D 入口每 384 帧回调一次；1152 帧 = 3 块，全部进入仲裁并落 sink，
/// 含重复值（D force 不去重）。倍率/占空比都用生产函数。
#[test]
fn d_entry_callback_full_pipeline_emits_every_block() {
    let sink = RecordingSink::default();
    let ah = audio_state_with_sink(&sink);
    let epoch = ah.audio_output_epoch();
    let token = ah.audio_config_token();
    let motor = ah.motor_config_token();

    let p = preset_params(&XBOX_PRESETS[0]);
    let xp = params_for_engine(&p);
    let mut d = DMode::new(48_000.0);
    let mut duty = DutyGuard::new();
    let mut signal = Vec::new();
    for level in [0.5f32, 0.05, 0.0] {
        signal.extend(pcm(384, level, level));
    }
    let mut now = 0u64;
    d.push_pcm_with_callback(&signal, 2, &xp, &mut |l, r| {
        let scaled = scale_d_output(l, r, p.master, p.low, p.high, 100, 100);
        let guarded = duty.apply(now, scaled);
        let _ = ah.submit_audio_block_checked(epoch, guarded, true, token, motor);
        now += 8;
    });
    assert_eq!(
        sink.rows(),
        vec![
            Row { left: 46260, right: 46260, force: true },
            Row { left: 46260, right: 46260, force: true },
            Row { left: 21331, right: 21331, force: true },
        ],
        "三块 384 帧必须全部经生产倍率/保护/仲裁落到 sink"
    );
}

/// 383 + 1: 残块不产生输出，凑满第 384 帧只回调一次。
#[test]
fn block_383_plus_1_emits_exactly_once() {
    let p = preset_params(&XBOX_PRESETS[0]);
    let xp = params_for_engine(&p);
    let mut d = DMode::new(48_000.0);
    let mut calls = 0usize;
    d.push_pcm_with_callback(&pcm(383, 0.8, 0.8), 2, &xp, &mut |_, _| calls += 1);
    assert_eq!(calls, 0, "383 帧不足一块，不得提前发出");
    d.push_pcm_with_callback(&[0.8, 0.8], 2, &xp, &mut |_, _| calls += 1);
    assert_eq!(calls, 1, "第 384 帧必须且只能回调一次");
}

/// 非有限采样: DMF 预检 reset 且不回调（生产 caller 需显式 invalidate，
/// 本测试锁住 D 入口不产生假块的行为）。
#[test]
fn invalid_pcm_emits_no_block() {
    let p = preset_params(&XBOX_PRESETS[0]);
    let xp = params_for_engine(&p);
    let mut d = DMode::new(48_000.0);
    let mut calls = 0usize;
    let out = d.push_pcm_with_callback(&[f32::NAN, 0.0], 2, &xp, &mut |_, _| calls += 1);
    assert_eq!(out, (0.0, 0.0));
    assert_eq!(calls, 0);
}

/// 旧 audio epoch 的块必须拒绝，且不得污染显示/消费值；新 epoch 正常。
#[test]
fn old_audio_epoch_rejected_without_display_pollution() {
    let sink = RecordingSink::default();
    let ah = audio_state_with_sink(&sink);
    let token = ah.audio_config_token();
    let motor = ah.motor_config_token();
    let old_epoch = ah.audio_output_epoch();
    assert_eq!(
        ah.submit_audio_block_checked(old_epoch, c(111, 222), true, token, motor),
        SubmitOutcome::Sent
    );
    let new_epoch = ah
        .invalidate_audio_output_checked(AUDIO_STATUS_RUNNING, old_epoch, token)
        .expect("当前批次边界应成功");
    assert!(new_epoch > old_epoch);
    let display_before = ah.output();
    let rows_before = sink.rows().len();
    assert_eq!(
        ah.submit_audio_block_checked(old_epoch, c(999, 999), true, token, motor),
        SubmitOutcome::RejectedEpoch
    );
    assert_eq!(sink.rows().len(), rows_before, "旧 epoch 不得落 sink");
    assert_eq!(ah.output(), display_before, "旧 epoch 不得污染显示值");
}

/// stop 永久生效: 之后非零提交全部 Stopped，配置边界也不会再走普通 dispatch。
#[test]
fn stop_rejects_nonzero_and_blocks_later_boundaries() {
    let sink = RecordingSink::default();
    let ah = audio_state_with_sink(&sink);
    let token = ah.audio_config_token();
    let motor = ah.motor_config_token();
    ah.stop_output();
    let rows_after_stop = sink.rows().len();
    assert_eq!(
        sink.rows().last().copied(),
        Some(Row { left: 0, right: 0, force: true }),
        "stop 必须经注入 sink 记录真实清理"
    );
    let epoch = ah.audio_output_epoch();
    assert_eq!(
        ah.submit_audio_block_checked(epoch, c(123, 456), true, token, motor),
        SubmitOutcome::Stopped
    );
    ah.invalidate_audio_output(AUDIO_STATUS_OFF);
    assert_eq!(sink.rows().len(), rows_after_stop, "stop 后边界不得再发普通输出");
}

/// 纯仲裁: audio/game 独立贡献逐马达 max；game 关闭回落到 audio。
#[test]
fn game_max_and_close_fall_back_to_audio() {
    let sink = RecordingSink::default();
    let mut state = OutputState::new();
    let ae = state.begin_audio_epoch();
    let ge = state.begin_game_epoch();
    assert_eq!(
        state.submit_audio(ae, c(1000, 500), true, 0, DEFAULT_REFRESH_MS, &sink),
        SubmitOutcome::Sent
    );
    assert_eq!(
        state.submit_game(ge, c(3000, 100), true, true, 1, DEFAULT_REFRESH_MS, &sink),
        SubmitOutcome::Sent
    );
    assert_eq!(sink.rows().last().unwrap().left, 3000);
    assert_eq!(sink.rows().last().unwrap().right, 500, "max 是逐马达，不是整帧");
    assert_eq!(
        state.submit_game(ge, c(0, 0), true, true, 2, DEFAULT_REFRESH_MS, &sink),
        SubmitOutcome::Sent
    );
    assert_eq!(sink.rows().last().unwrap().left, 1000);
    assert_eq!(sink.rows().last().unwrap().right, 500);
}

/// 关闭再开启后，迟到的旧音频/idle/错误清理都不得覆盖新代输出。
#[test]
fn reopening_rejects_old_blocks_idle_and_cleanup() {
    let sink = RecordingSink::default();
    let ah = audio_state_with_sink(&sink);
    let old_epoch = ah.audio_output_epoch();
    let old_token = ah.audio_config_token();
    let motor = ah.motor_config_token();
    ah.submit_audio_block_checked(old_epoch, c(100, 100), true, old_token, motor);
    let mut cfg = sorahk::config::AudioHapticsConfig::default();
    cfg.audio_algorithm_mode = Some("d".into());
    cfg.enabled = false;
    ah.apply_config(&cfg);
    cfg.enabled = true;
    ah.apply_config(&cfg);
    let epoch = ah.audio_output_epoch();
    let token = ah.audio_config_token();
    assert_eq!(ah.submit_audio_block_checked(epoch, c(500, 700), true, token, motor), SubmitOutcome::Sent);
    let count = sink.rows().len();
    assert_eq!(ah.submit_audio_block_checked(old_epoch, c(999, 999), true, old_token, motor), SubmitOutcome::RejectedEpoch);
    ah.publish_audio_idle_block(old_epoch, old_token);
    assert_eq!(ah.invalidate_audio_output_checked(AUDIO_STATUS_OFF, old_epoch, old_token), None);
    assert_eq!(sink.rows().len(), count);
    assert_eq!(ah.output(), (500, 700));
}

/// 倍率变更期间及完成后，不接纳旧倍率批次。
#[test]
fn motor_configuration_rejects_in_flight_values() {
    let sink = RecordingSink::default();
    let ah = audio_state_with_sink(&sink);
    let epoch = ah.audio_output_epoch();
    let token = ah.audio_config_token();
    let old_motor = ah.motor_config_token();
    ah.begin_motor_config_update();
    assert_eq!(ah.submit_audio_block_checked(epoch, c(100, 200), true, token, old_motor), SubmitOutcome::RejectedEpoch);
    ah.end_motor_config_update();
    assert_eq!(ah.submit_audio_block_checked(epoch, c(100, 200), true, token, old_motor), SubmitOutcome::RejectedEpoch);
    assert_eq!(ah.submit_audio_block_checked(epoch, c(100, 200), true, token, ah.motor_config_token()), SubmitOutcome::Sent);
    assert_eq!(sink.rows().len(), 1);
}

/// ABC 相同 game 不能永久抑制：250ms 低层刷新保留马达通电。
#[test]
fn abc_identical_game_refreshes_after_250ms() {
    let sink = RecordingSink::default();
    let mut state = OutputState::new();
    let ge = state.begin_game_epoch();
    assert_eq!(
        state.submit_game(ge, c(2000, 2000), true, false, 0, DEFAULT_REFRESH_MS, &sink),
        SubmitOutcome::Sent
    );
    assert_eq!(
        state.submit_game(ge, c(2000, 2000), false, false, 15, DEFAULT_REFRESH_MS, &sink),
        SubmitOutcome::Suppressed
    );
    assert_eq!(
        state.submit_game(ge, c(2000, 2000), false, false, 250, DEFAULT_REFRESH_MS, &sink),
        SubmitOutcome::Sent
    );
}

/// 占空比保护从任意时钟起点都不应在首 5 秒误限幅；
/// 10 秒持续高输出后 60%，再 5 秒释放。
#[test]
fn duty_guard_no_false_cap_at_clock_origin() {
    for start in [0u64, 1_000_000u64] {
        let mut duty = DutyGuard::new();
        let hot = c(60000, 60000);
        assert_eq!(duty.apply(start, hot), hot, "start={start}: 首次热块不得被限幅");
        assert_eq!(duty.apply(start + 8, hot), hot);
        assert_eq!(duty.apply(start + 10_000, hot), c(36000, 36000));
        assert_eq!(duty.apply(start + 14_999, hot), c(36000, 36000));
        assert_eq!(duty.apply(start + 15_000, hot), hot);
    }
}
