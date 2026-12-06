//! Replay 3,350 original Xbox oracle calls against the real production crate.
//!
//! Source: oracle_xbox_074240_scenarios.tsv (observations of HapticsRouter v2.5,
//! function 0x140074240). Original target SHA-256:
//! 2adde753203beebe0b200a2d8a2c392d2ec3a35a1c443892ef137b6c5b726d31.
//! Fixture provenance and source digests are in fixtures/haptics_xbox_oracle.tsv.
//! All 15 initial states were explicitly checked in the original oracle JSON;
//! all are zero. They are stored and decoded, never implicitly defaulted away.
//! No original executable, decompiled source, device, or lab files are needed.
//!
//! Outputs and all non-float state bytes must match exactly. Float bit equality
//! is reported independently from the practical <=4 ULP state tolerance: CRT
//! expf/powf differences can produce 1 ULP without changing the u8 result.
//! Every float difference is printed with case/frame/offset/bits/ULP; >4 ULP or
//! any non-finite result fails. Passing this tolerance is NOT exact state parity.
//! Replay carries the actual Rust state forward, never the expected snapshot.
//!
//! CI owner must compile BOTH the crate and this test with opt-level=z, e.g.
//! CARGO_PROFILE_RELEASE_OPT_LEVEL=z cargo test --release --locked
//!     --test haptics_xbox_oracle_tests -- --nocapture
//! The workflow is maintained separately; this test does not claim it has run.

use sorahk::audio_haptics::xbox_original::{XboxChannel, XboxParams};
use std::collections::HashSet;

const FIXTURE: &str = include_str!("fixtures/haptics_xbox_oracle.tsv");
const FLOAT_FIELDS: [(usize, &str); 7] = [
    (0, "adaptive_env"),
    (4, "fast_env"),
    (8, "slow_env"),
    (12, "smoothed"),
    (24, "fatigue_env"),
    (28, "kick_env"),
    (36, "background_env"),
];
const MAX_STATE_ULP: u32 = 4;
const CASES: [(&str, usize); 15] = [
    ("silence_200", 200),
    ("step_long_steady", 450),
    ("pulse_interval_5on10off", 150),
    ("fade_up_down", 500),
    ("random_300", 300),
    ("rate_62_5", 350),
    ("rate_250", 350),
    ("rate_500", 350),
    ("default_step_0_5", 100),
    ("hidden_nonzero_probe", 100),
    ("max_output_0", 100),
    ("max_output_128", 100),
    ("max_output_255", 100),
    ("gain_0_5", 100),
    ("gain_3_0", 100),
];

fn decode_hex<const N: usize>(text: &str) -> [u8; N] {
    assert!(text.is_ascii(), "non-ASCII fixture hex");
    assert_eq!(text.len(), N * 2, "wrong fixture byte length");
    std::array::from_fn(|i| {
        u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).expect("invalid fixture hex")
    })
}

fn word(bytes: &[u8], offset: usize) -> [u8; 4] {
    bytes[offset..offset + 4].try_into().unwrap()
}

fn float(bytes: &[u8], offset: usize) -> f32 {
    f32::from_le_bytes(word(bytes, offset))
}

fn int(bytes: &[u8], offset: usize) -> i32 {
    i32::from_le_bytes(word(bytes, offset))
}

// Explicit little-endian field decoding: integer slots must NOT be read as f32
// and cast. In particular the five hidden slots alternate float/int/float/int/float.
fn decode_params(b: &[u8; 72]) -> XboxParams {
    XboxParams {
        gain: float(b, 0),
        deadzone: float(b, 4),
        output_gate: int(b, 8),
        gamma: float(b, 12),
        attack_ms: float(b, 16),
        release_ms: float(b, 20),
        kick: int(b, 24),
        kick_ms: float(b, 28),
        adaptive_floor: float(b, 32),
        transient_focus: float(b, 36),
        fatigue_protect: float(b, 40),
        background_protect: float(b, 44),
        reserved_48: float(b, 48),
        reserved_52: int(b, 52),
        reserved_56: float(b, 56),
        reserved_60: int(b, 60),
        reserved_64: float(b, 64),
        max_output: int(b, 68),
    }
}

fn decode_state(b: &[u8; 40]) -> XboxChannel {
    XboxChannel {
        adaptive_env: float(b, 0),
        fast_env: float(b, 4),
        slow_env: float(b, 8),
        smoothed: float(b, 12),
        gate_on: b[16],
        reserved_padding: b[17..20].try_into().unwrap(),
        peak_hold: int(b, 20),
        fatigue_env: float(b, 24),
        kick_env: float(b, 28),
        kick_hold: int(b, 32),
        background_env: float(b, 36),
    }
}

// Monotonic IEEE-754 ordering, including negative floats. Signed zeros are one
// representable step apart here and remain a bit difference in the exact report.
fn ulp_distance(a: f32, b: f32) -> Option<u32> {
    if !a.is_finite() || !b.is_finite() {
        return None;
    }
    fn ordered(value: f32) -> u32 {
        let bits = value.to_bits();
        if bits & 0x8000_0000 != 0 {
            !bits
        } else {
            bits | 0x8000_0000
        }
    }
    Some(ordered(a).abs_diff(ordered(b)))
}

#[test]
fn original_oracle_outputs_and_state() {
    assert!(
        cfg!(target_endian = "little"),
        "state_bytes needs LE target"
    );
    assert_eq!(std::mem::size_of::<XboxParams>(), 72);
    assert_eq!(std::mem::size_of::<XboxChannel>(), 40);
    let mut lines = FIXTURE.lines().filter(|line| !line.starts_with('#'));
    assert_eq!(
        lines.next(),
        Some(
            "case_id\tframe_index\trms\trate_hz\tcfg_hex\toutput_u8\tstate_hex\tinitial_state_hex"
        )
    );

    let mut channel = XboxChannel::default();
    let mut current_case = "";
    let mut seen = HashSet::new();
    let mut next_frame = 0;
    let mut counts = Vec::new();
    let mut calls = 0;
    let mut hidden_calls = 0;
    let mut nonzero_initial_states = 0;
    let mut output_mismatches = 0;
    let mut nonfloat_mismatch_frames = 0;
    let mut nonfloat_mismatch_bytes = 0;
    let mut exact_state_frames = 0;
    let mut exact_float_frames = 0;
    let mut float_mismatches = [0usize; 7];
    let mut maximum_ulp = [0u32; 7];
    let mut over_tolerance = 0;
    let mut nonfinite = 0;

    for line in lines {
        let fields: Vec<_> = line.split('\t').collect();
        assert_eq!(fields.len(), 8, "malformed fixture row {}", calls + 1);
        let case = fields[0];
        let frame: usize = fields[1].parse().expect("invalid frame index");
        if case != current_case {
            if !current_case.is_empty() {
                counts.push((current_case, next_frame));
            }
            assert!(seen.insert(case), "case {case} is not contiguous");
            current_case = case;
            next_frame = 0;
            let initial = decode_hex::<40>(fields[7]);
            nonzero_initial_states += usize::from(initial.iter().any(|&b| b != 0));
            channel = decode_state(&initial);
            assert_eq!(channel.state_bytes(), &initial, "{case}: initial state");
        } else {
            assert_eq!(fields[7], "-", "{case}/{frame}: unexpected state reset");
        }
        assert_eq!(frame, next_frame, "{case}: missing/reordered frame");
        next_frame += 1;
        // Parse straight to f32; do not introduce a decimal -> f64 -> f32 step.
        let rms: f32 = fields[2].parse().expect("invalid rms");
        let rate: f32 = fields[3].parse().expect("invalid rate");
        assert!(rms.is_finite() && rate.is_finite(), "{case}/{frame}: input");
        let cfg = decode_hex::<72>(fields[4]);
        hidden_calls += usize::from(cfg[48..68].iter().any(|&b| b != 0));
        let expected_output: u8 = fields[5].parse().expect("invalid u8 output");
        let expected_state = decode_hex::<40>(fields[6]);
        let actual_output = channel.step(rms, rate, &decode_params(&cfg));
        let actual_state = channel.state_bytes();
        calls += 1;

        if actual_output != expected_output {
            output_mismatches += 1;
            eprintln!(
                "OUTPUT {case}/{frame}: expected={expected_output} actual={actual_output} rms_bits={:08x} rate_bits={:08x}",
                rms.to_bits(),
                rate.to_bits()
            );
        }
        let mut different_nonfloat = false;
        // gate_on + its three padding bytes + peak_hold; then kick_hold.
        for offset in (16..24).chain(32..36) {
            if actual_state[offset] != expected_state[offset] {
                different_nonfloat = true;
                nonfloat_mismatch_bytes += 1;
                eprintln!(
                    "NONFLOAT {case}/{frame} offset=0x{offset:02x}: expected={:02x} actual={:02x}",
                    expected_state[offset], actual_state[offset]
                );
            }
        }
        nonfloat_mismatch_frames += usize::from(different_nonfloat);
        exact_state_frames += usize::from(actual_state == &expected_state);
        let mut different_float = false;
        for (index, &(offset, name)) in FLOAT_FIELDS.iter().enumerate() {
            let actual = float(actual_state, offset);
            let expected = float(&expected_state, offset);
            let equal_bits = actual.to_bits() == expected.to_bits();
            if !equal_bits {
                different_float = true;
                float_mismatches[index] += 1;
            }
            match ulp_distance(actual, expected) {
                Some(ulp) => {
                    maximum_ulp[index] = maximum_ulp[index].max(ulp);
                    if !equal_bits {
                        eprintln!(
                            "FLOAT {case}/{frame} {name} offset=0x{offset:02x}: expected={expected:?} (0x{:08x}) actual={actual:?} (0x{:08x}) ULP={ulp} limit={MAX_STATE_ULP}",
                            expected.to_bits(),
                            actual.to_bits()
                        );
                    }
                    over_tolerance += usize::from(ulp > MAX_STATE_ULP);
                }
                None => {
                    nonfinite += 1;
                    eprintln!(
                        "FLOAT INVALID {case}/{frame} {name} offset=0x{offset:02x}: expected_bits={:08x} actual_bits={:08x}; non-finite, ULP undefined",
                        expected.to_bits(),
                        actual.to_bits()
                    );
                }
            }
        }
        exact_float_frames += usize::from(!different_float);
    }
    counts.push((current_case, next_frame));
    let max_ulp = *maximum_ulp.iter().max().unwrap();
    eprintln!(
        "ORACLE calls={calls} cases={} output_exact={} nonfloat_exact_frames={} nonfloat_mismatch_bytes={nonfloat_mismatch_bytes}",
        counts.len(),
        calls - output_mismatches,
        calls - nonfloat_mismatch_frames
    );
    eprintln!(
        "STATE exact_40byte_frames={exact_state_frames}/{calls} float_bit_exact_frames={exact_float_frames}/{calls} float_bit_differences={} max_ULP={max_ulp} over_{MAX_STATE_ULP}_ULP={over_tolerance} nonfinite={nonfinite}; tolerance is NOT exact parity",
        float_mismatches.iter().sum::<usize>()
    );
    for (index, &(offset, name)) in FLOAT_FIELDS.iter().enumerate() {
        eprintln!(
            "STATE_FIELD {name} offset=0x{offset:02x} exact_values={}/{} different_bits={} max_ULP={}",
            calls - float_mismatches[index],
            calls,
            float_mismatches[index],
            maximum_ulp[index]
        );
    }
    assert_eq!(counts.as_slice(), CASES.as_slice(), "fixture case coverage");
    assert_eq!(calls, 3350, "fixture call coverage");
    assert_eq!(hidden_calls, 100, "hidden parameter coverage");
    assert_eq!(
        nonzero_initial_states, 0,
        "oracle initial-state inventory changed"
    );
    // All rows have been checked and diagnostics emitted before failing.
    assert_eq!(output_mismatches, 0, "u8 output must be exact");
    assert_eq!(nonfloat_mismatch_bytes, 0, "non-float state must be exact");
    assert_eq!(nonfinite, 0, "non-finite state is never tolerated");
    assert_eq!(
        over_tolerance, 0,
        "state exceeds practical {MAX_STATE_ULP} ULP tolerance; max={max_ulp}"
    );
}

#[test]
fn decoders_preserve_nonzero_state_and_hidden_field_types() {
    // Synthetic decoder guard, not extra oracle calls: all 40 bytes are nonzero,
    // including padding and signed counters. The actual fixture currently starts
    // from zero, so this separately prevents a decoder silently using Default.
    let bytes: [u8; 40] = std::array::from_fn(|i| (i as u8) + 128);
    assert_eq!(decode_state(&bytes).state_bytes(), &bytes);
    let mut cfg = [0u8; 72];
    for (offset, value) in [(48, 0.375f32), (56, 12.5), (64, 81.25)] {
        cfg[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    for (offset, value) in [(8, -54i32), (24, 180), (52, -123), (60, 234), (68, 235)] {
        cfg[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    let p = decode_params(&cfg);
    assert_eq!(p.reserved_48.to_bits(), 0.375f32.to_bits());
    assert_eq!(p.reserved_56.to_bits(), 12.5f32.to_bits());
    assert_eq!(p.reserved_64.to_bits(), 81.25f32.to_bits());
    assert_eq!((p.reserved_52, p.reserved_60), (-123, 234));
    assert_eq!((p.output_gate, p.kick, p.max_output), (-54, 180, 235));
}

#[test]
fn ulp_reporting_keeps_bit_differences_and_rejects_nonfinite() {
    let base = 0.5f32;
    assert_eq!(ulp_distance(base, base), Some(0));
    assert_eq!(
        ulp_distance(base, f32::from_bits(base.to_bits() + 1)),
        Some(1)
    );
    assert_eq!(
        ulp_distance(base, f32::from_bits(base.to_bits() + 4)),
        Some(4)
    );
    assert_eq!(
        ulp_distance(base, f32::from_bits(base.to_bits() + 5)),
        Some(5)
    );
    assert_eq!(
        ulp_distance(-base, f32::from_bits((-base).to_bits() + 1)),
        Some(1)
    );
    assert_eq!(ulp_distance(-0.0, 0.0), Some(1));
    assert_eq!(ulp_distance(f32::NAN, base), None);
    assert_eq!(ulp_distance(f32::INFINITY, f32::INFINITY), None);
}
