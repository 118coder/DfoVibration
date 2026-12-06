//! Revision 1 calibration contracts: production tables, PCM wrapper and output scaling.
//! Deterministic 48kHz/1kHz sine cases from d_presets_20261207. No device or lab files.
//! Metrics are max(L,R), normalized to 0..255; area is level*ms, before DutyGuard.
use sorahk::audio_haptics::d_mode::{DMode, XboxProfile, calibrated_params};
use sorahk::audio_haptics::mapping::XBOX_PRESETS;
use sorahk::audio_haptics::xbox_original::XboxParams;
use sorahk::vibration::output::scale_d_output;

const PROFILES: [XboxProfile; 7] = [XboxProfile::Balanced, XboxProfile::Impact,
    XboxProfile::Sustain, XboxProfile::Soft, XboxProfile::Full, XboxProfile::Heavy,
    XboxProfile::Crisp];

fn render(profile: usize, blocks: usize, signal: impl Fn(usize) -> (f64, f64)) -> Vec<[f64; 2]> {
    let params = calibrated_params(PROFILES[profile]);
    let preset = &XBOX_PRESETS[profile];
    let mut d = DMode::new(48_000.0);
    let mut output = Vec::with_capacity(blocks);
    for block in 0..blocks {
        let (l, r) = signal(block);
        let mut pcm = Vec::with_capacity(768);
        for sample in 0..384 {
            let t = (block * 384 + sample) as f64 / 48_000.0;
            let wave = (std::f64::consts::TAU * 1000.0 * t).sin() * 2.0_f64.sqrt();
            pcm.extend([(l * wave) as f32, (r * wave) as f32]);
        }
        d.push_pcm_with_callback(&pcm, 2, &params, &mut |l, r| {
            let out = scale_d_output(l, r, preset.master_gain_pct,
                preset.low_gain_pct, preset.high_gain_pct, 100, 100);
            output.push([out.left as f64 / 257.0, out.right as f64 / 257.0]);
        });
    }
    assert_eq!(output.len(), blocks);
    output
}
fn levels(x: &[[f64; 2]]) -> Vec<f64> { x.iter().map(|v| v[0].max(v[1])).collect() }
fn pulse(p: usize, rms: f64, width: usize) -> Vec<f64> {
    levels(&render(p, 150, |i| if (50..50 + width).contains(&i) {(rms, rms)} else {(0.0, 0.0)}))
}
fn mean(x: &[f64]) -> f64 { x.iter().sum::<f64>() / x.len() as f64 }
fn peak(x: &[f64]) -> f64 { x.iter().copied().fold(0.0, f64::max) }
fn p95(x: &[f64]) -> f64 {
    let mut v = x.to_vec(); v.sort_by(f64::total_cmp); v[(v.len() as f64 * 0.95).ceil() as usize - 1]
}
fn tail(x: &[f64], off: usize) -> usize {
    x[off..].iter().rposition(|v| *v > 0.0).map_or(0, |i| (i + 1) * 8)
}
fn jump(x: &[f64]) -> f64 {
    x.windows(2).map(|v| (v[1] - v[0]).abs()).fold(x[0].abs(), f64::max)
}
fn fields(p: XboxParams) -> [f32; 18] {
    [p.gain, p.deadzone, p.output_gate as f32, p.gamma, p.attack_ms, p.release_ms,
     p.kick as f32, p.kick_ms, p.adaptive_floor, p.transient_focus, p.fatigue_protect,
     p.background_protect, p.reserved_48, p.reserved_52 as f32, p.reserved_56,
     p.reserved_60 as f32, p.reserved_64, p.max_output as f32]
}

#[test]
fn balanced_is_frozen_original_with_unity_multipliers() {
    // Explicit original baseline is intentional; variant parameter tables are never copied.
    let frozen = [1.5, 0.095, 54.0, 1.28, 3.0, 20.0, 180.0, 12.0, 0.24, 0.36,
        0.24, 0.16, 0.0, 0.0, 0.0, 0.0, 0.0, 235.0];
    assert_eq!(fields(XboxParams::default()), frozen);
    assert_eq!(fields(calibrated_params(XboxProfile::Balanced)), frozen);
    assert_eq!(XBOX_PRESETS.len(), 7);
    let p = &XBOX_PRESETS[0];
    assert_eq!((p.master_gain_pct, p.low_gain_pct, p.high_gain_pct), (100, 100, 100));
}

#[test]
fn impact_increases_peak_and_first_40ms_area() {
    let b = pulse(0, 0.35, 4); let x = pulse(1, 0.35, 4);
    let (ba, xa) = (b[50..55].iter().sum::<f64>() * 8.0, x[50..55].iter().sum::<f64>() * 8.0);
    println!("impact peak {} -> {}, first40 area {ba} -> {xa}", peak(&b), peak(&x));
    assert!(peak(&x) > peak(&b)); assert!(xa > ba * 1.2);
}

#[test]
fn sustain_reduces_steady_mean_and_p95_but_keeps_events() {
    let run = |p| levels(&render(p, 1125, |i| if (50..1000).contains(&i) {(0.6, 0.6)} else {(0.0, 0.0)}));
    let b = run(0); let x = run(2); let (bs, xs) = (&b[250..938], &x[250..938]);
    println!("sustain mean {} -> {}, p95 {} -> {}, pulse {}", mean(bs), mean(xs), p95(bs), p95(xs), peak(&pulse(2, 0.35, 4)));
    assert!(mean(xs) < mean(bs) * 0.5); assert!(p95(xs) < p95(bs) * 0.5);
    assert!(peak(&pulse(2, 0.35, 4)) > 70.0);
}

#[test]
fn soft_reduces_peak_and_maximum_jump() {
    let b = pulse(0, 0.35, 4); let x = pulse(3, 0.35, 4);
    println!("soft peak {} -> {}, max jump {} -> {}", peak(&b), peak(&x), jump(&b), jump(&x));
    assert!(peak(&x) > 0.0 && peak(&x) < peak(&b) * 0.5);
    assert!(jump(&x) < jump(&b) * 0.25);
}

#[test]
fn full_extends_real_zero_pcm_tail_with_bounded_duration() {
    for rms in [0.2, 0.35, 0.6] {
        for width in [1, 4] {
            let b = pulse(0, rms, width); let x = pulse(4, rms, width); let off = 50 + width;
            println!("full rms {rms} width {}ms tail {} -> {}ms", width * 8, tail(&b, off), tail(&x, off));
            assert!(tail(&x, off) > tail(&b, off)); assert!(tail(&x, off) <= 320);
            assert!(x[off..].iter().sum::<f64>() > b[off..].iter().sum::<f64>());
        }
    }
}

#[test]
fn heavy_biases_left_area_without_final_saturation() {
    let x = render(5, 150, |i| if (50..54).contains(&i) {(0.35, 0.35)} else {(0.0, 0.0)});
    let l = x.iter().map(|v| v[0]).sum::<f64>(); let r = x.iter().map(|v| v[1]).sum::<f64>();
    println!("heavy left/right area ratio {}", l / r);
    assert!(r > 0.0 && l / r > 1.4 && l / r < 1.5);
    let high = levels(&render(5, 2125, |i| if i < 2000 {(0.7, 0.7)} else {(0.0, 0.0)}));
    assert!(peak(&high) < 230.0, "peak {}", peak(&high));
}

#[test]
fn crisp_rejects_steady_background_without_erasing_events() {
    let events = [250, 500, 750];
    let run = |p| levels(&render(p, 1125, |i| {
        let a = if i >= 1000 {0.0} else {0.38 + if events.iter().any(|e| (*e..*e + 4).contains(&i)) {0.3} else {0.0}};
        (a, a)
    }));
    let stats = |x: &[f64]| {
        let bg: Vec<f64> = (100..1000).filter(|i| events.iter().all(|e| !(*e - 10..*e + 32).contains(i))).map(|i| x[i]).collect();
        let ev: Vec<f64> = events.iter().flat_map(|e| x[*e..*e + 5].iter().copied()).collect();
        (mean(&bg), mean(&ev))
    };
    let (bb, be) = stats(&run(0)); let (xb, xe) = stats(&run(6));
    println!("crisp background {bb} -> {xb}, event {be} -> {xe}");
    assert!(xb < bb * 0.1); assert!(xe > be * 0.7);
    assert!(xe * bb > be * xb * 5.0);
}

#[test]
fn crisp_separates_close_double_pulses_and_keeps_second_event() {
    let run = |p| levels(&render(p, 150, |i| if (50..53).contains(&i) || (56..59).contains(&i) {(0.35, 0.35)} else {(0.0, 0.0)}));
    let b = run(0); let x = run(6);
    let zeros = |v: &[f64]| v[53..56].iter().filter(|v| **v == 0.0).count() * 8;
    println!("double pulse zero gap {} -> {}ms, second peak {}", zeros(&b), zeros(&x), peak(&x[56..59]));
    assert!(zeros(&x) > zeros(&b)); assert!(peak(&x[56..59]) > 100.0);
}
