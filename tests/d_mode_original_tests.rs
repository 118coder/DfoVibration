//! 生产 DMode 包装层集成测试。
//! 来源：外部实验室测试脚本 d_mode_wrapper_tests.rs 的 8 项测试。
//! 直接使用 sorahk 公开类型；参数构造沿用 dsp.rs 的 preset_params 测试惯例。

use sorahk::audio_haptics::d_mode::{DMode, XboxProfile, params_for_engine, profile_for_engine};
use sorahk::audio_haptics::mapping::{EngineParams, Preset, XBOX_PRESETS};
use sorahk::audio_haptics::xbox_original::{XboxChannel, XboxParams};
use sorahk::state::audio_state::AUDIO_ALGO_D;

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
        d_profile_id: 255,
        d_profile_revision: 0,
        c_upgrade: 70,
        c_sustain_suppress: 90,
        c_bgm_filter: true,
    }
}

fn pcm(n: usize, l: f32, r: f32) -> Vec<f32> {
    (0..n).flat_map(|_| [l, r]).collect()
}

#[test]
fn block_boundary_and_channel_isolation() {
    let p = XboxParams::default();
    let mut d = DMode::new(48000.0);
    assert_eq!(d.push_pcm(&pcm(383, 0.5, 0.0), 2, &p), (0.0, 0.0));
    let out = d.push_pcm(&[0.5, 0.0], 2, &p);
    let mut c = XboxChannel::default();
    assert_eq!(out, (c.step(0.5, 125.0, &p) as f32 / 255.0, 0.0));

    let mut d = DMode::new(48000.0);
    let out = d.push_pcm(&pcm(384, 0.0, 0.5), 2, &p);
    assert_eq!(out.0, 0.0);
    assert!(out.1 > 0.0);
}

#[test]
fn callback_keeps_every_block_including_identical_peaks() {
    let p = XboxParams::default();
    let mut d = DMode::new(48000.0);
    let data: Vec<f32> = [0.5, 0.05, 0.0].into_iter()
        .flat_map(|level| pcm(384, level, level)).collect();
    let mut blocks = Vec::new();
    let last = d.push_pcm_with_callback(&data, 2, &p, &mut |l, r| {
        blocks.push(((l * 255.0).round() as u8, (r * 255.0).round() as u8));
    });
    assert_eq!(blocks, [(180, 180), (180, 180), (83, 83)]);
    assert_eq!(last, (83.0 / 255.0, 83.0 / 255.0));
}

#[test]
fn callback_waits_for_complete_window_and_rejects_bad_packet_before_publish() {
    let p = XboxParams::default();
    let mut d = DMode::new(48000.0);
    let mut blocks = Vec::new();
    d.push_pcm_with_callback(&pcm(383, 0.5, 0.0), 2, &p, &mut |l, r| blocks.push((l, r)));
    assert!(blocks.is_empty());
    d.push_pcm_with_callback(&[0.5, 0.0], 2, &p, &mut |l, r| blocks.push((l, r)));
    assert_eq!(blocks, [(180.0 / 255.0, 0.0)]);
    blocks.clear();
    let mut invalid = pcm(384, 0.5, 0.0);
    invalid.extend([f32::NAN, 0.0]);
    assert_eq!(d.push_pcm_with_callback(&invalid, 2, &p, &mut |l, r| blocks.push((l, r))), (0.0, 0.0));
    assert!(blocks.is_empty());
}

#[test]
fn packet_partition_does_not_change_pcm_result() {
    let p = XboxParams::default();
    let signal: Vec<f32> = (0..384 * 20)
        .flat_map(|i| {
            let x = if i % 1152 < 384 { 0.6 } else { 0.0 };
            [x, x * 0.3]
        })
        .collect();
    let mut a = DMode::new(48000.0);
    let mut b = DMode::new(48000.0);
    let expected = a.push_pcm(&signal, 2, &p);
    // 每包保留完整立体声帧，但刻意不对齐 384 帧的算法块。
    for chunk in signal.chunks(74) {
        b.push_pcm(chunk, 2, &p);
    }
    assert_eq!(b.last_output(), expected);
}

#[test]
fn idle_zero_freezes_partial_and_algorithm_state() {
    let p = XboxParams::default();
    let mut a = DMode::new(48000.0);
    let mut b = DMode::new(48000.0);
    for d in [&mut a, &mut b] {
        d.push_pcm(&pcm(500, 0.5, 0.2), 2, &p);
    }
    let before = a.last_output();
    for _ in 0..100 {
        assert_eq!(a.idle_output(), (0.0, 0.0));
    }
    assert_eq!(a.last_output(), before);
    assert_eq!(
        a.push_pcm(&pcm(268, 0.5, 0.2), 2, &p),
        b.push_pcm(&pcm(268, 0.5, 0.2), 2, &p)
    );
}

#[test]
fn zero_pcm_releases_and_reset_removes_old_output() {
    let p = XboxParams::default();
    let mut d = DMode::new(48000.0);
    assert!(d.push_pcm(&pcm(384, 0.8, 0.8), 2, &p).0 > 0.0);
    assert_eq!(d.push_pcm(&pcm(48000, 0.0, 0.0), 2, &p), (0.0, 0.0));
    d.push_pcm(&pcm(500, 0.8, 0.8), 2, &p);
    d.reset();
    assert_eq!(d.last_output(), (0.0, 0.0));
    assert_eq!(d.push_pcm(&pcm(383, 0.0, 0.0), 2, &p), (0.0, 0.0));
}

#[test]
fn balanced_exact_defaults_and_variants_distinct() {
    assert_eq!(XBOX_PRESETS.len(), 7);
    let p = preset_params(&XBOX_PRESETS[0]);
    assert_eq!(profile_for_engine(&p), XboxProfile::Balanced);
    let base = params_for_engine(&p);
    let expected = XboxParams::default();
    assert_eq!(base.gain, expected.gain);
    assert_eq!(base.deadzone, expected.deadzone);
    assert_eq!(base.output_gate, expected.output_gate);
    assert_eq!(base.gamma, expected.gamma);
    assert_eq!(base.attack_ms, expected.attack_ms);
    assert_eq!(base.release_ms, expected.release_ms);
    assert_eq!(base.kick, expected.kick);
    assert_eq!(base.kick_ms, expected.kick_ms);
    assert_eq!(base.adaptive_floor, expected.adaptive_floor);
    assert_eq!(base.transient_focus, expected.transient_focus);
    assert_eq!(base.fatigue_protect, expected.fatigue_protect);
    assert_eq!(base.background_protect, expected.background_protect);
    assert_eq!(base.reserved_48, expected.reserved_48);
    assert_eq!(base.reserved_52, expected.reserved_52);
    assert_eq!(base.reserved_56, expected.reserved_56);
    assert_eq!(base.reserved_60, expected.reserved_60);
    assert_eq!(base.reserved_64, expected.reserved_64);
    assert_eq!(base.max_output, expected.max_output);
    assert_eq!(base.output_gate, 54);
    assert_eq!(base.gamma, 1.28);
    assert_eq!(base.max_output, 235);

    let profiles = [
        XboxProfile::Impact,
        XboxProfile::Sustain,
        XboxProfile::Soft,
        XboxProfile::Full,
        XboxProfile::Heavy,
        XboxProfile::Crisp,
    ];
    for (preset, profile) in XBOX_PRESETS[1..].iter().zip(profiles) {
        let p = preset_params(preset);
        assert_eq!(profile_for_engine(&p), profile, "{}", preset.name);
        let v = params_for_engine(&p);
        assert!(
            v.gain != base.gain
                || v.gamma != base.gamma
                || v.kick != base.kick
                || v.release_ms != base.release_ms,
            "{}",
            preset.name
        );
    }
}

#[test]
fn native_rate_is_resampled_to_fixed_48k_blocks() {
    let p = XboxParams::default();
    for (rate, frames) in [(44100.0, 353usize), (96000.0, 768usize), (24000.0, 192usize)] {
        let mut d = DMode::new(rate);
        assert_eq!(d.push_pcm(&pcm(frames - 1, 0.5, 0.0), 2, &p), (0.0, 0.0));
        let mut c = XboxChannel::default();
        assert_eq!(
            d.push_pcm(&[0.5, 0.0], 2, &p),
            (c.step(0.5, 125.0, &p) as f32 / 255.0, 0.0)
        );
    }
    let signal: Vec<f32> = (0..44100)
        .flat_map(|i| [(i as f32 * 0.071).sin() * 0.4, 0.0])
        .collect();
    let mut a = DMode::new(44100.0);
    let mut b = DMode::new(44100.0);
    let expected = a.push_pcm(&signal, 2, &p);
    for chunk in signal.chunks(194) {
        b.push_pcm(chunk, 2, &p);
    }
    assert_eq!(b.last_output(), expected);
}

#[test]
fn invalid_pcm_clears_output_and_state() {
    let p = XboxParams::default();
    for invalid in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for frame in [[invalid, 0.0], [0.0, invalid]] {
            let mut d = DMode::new(48000.0);
            assert!(d.push_pcm(&pcm(500, 0.8, 0.8), 2, &p).0 > 0.0);
            assert_eq!(d.push_pcm(&frame, 2, &p), (0.0, 0.0));
            assert_eq!(d.last_output(), (0.0, 0.0));
            assert_eq!(d.push_pcm(&pcm(383, 0.5, 0.2), 2, &p), (0.0, 0.0));
            let mut fresh = DMode::new(48000.0);
            assert_eq!(
                d.push_pcm(&[0.5, 0.2], 2, &p),
                fresh.push_pcm(&pcm(384, 0.5, 0.2), 2, &p)
            );
        }
    }
}

#[test]
fn stereo_pcm_matches_direct_float_rms_reference() {
    let p = XboxParams::default();
    let mut d = DMode::new(48000.0);
    let mut l = XboxChannel::default();
    let mut r = XboxChannel::default();
    let mut seed = 123456789u32;
    for _ in 0..200 {
        let mut data = Vec::new();
        let (mut sl, mut sr) = (0.0f32, 0.0f32);
        for _ in 0..384 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let x = (seed >> 8) as f32 / 16777216.0 - 0.5;
            let y = x * 0.4;
            sl += x * x;
            sr += y * y;
            data.extend([x, y]);
        }
        let expected = (
            l.step((sl / 384.0).sqrt(), 125.0, &p) as f32 / 255.0,
            r.step((sr / 384.0).sqrt(), 125.0, &p) as f32 / 255.0,
        );
        assert_eq!(d.push_pcm(&data, 2, &p), expected);
    }
}
