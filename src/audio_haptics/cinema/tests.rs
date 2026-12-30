//! 2026-12-30 影音回放。合成测试信号只进内存，不访问声卡、游戏或手柄。
use super::*;
use std::f32::consts::TAU;

fn tone(hz: f32, t: f32) -> f32 {
    (TAU * hz * t).sin()
}
fn speech(t: f32) -> f32 {
    0.24 * tone(141.0, t) + 0.11 * tone(282.0, t) + 0.07 * tone(705.0, t) + 0.035 * tone(1551.0, t)
}
fn render(rate: u32, chunk: usize, f: impl Fn(f32) -> [f32; 2]) -> Vec<[f32; 2]> {
    render_seconds(rate, 0.5, chunk, f)
}
fn render_seconds(
    rate: u32,
    seconds: f32,
    chunk: usize,
    f: impl Fn(f32) -> [f32; 2],
) -> Vec<[f32; 2]> {
    render_seconds_with_gains(rate, seconds, chunk, CinemaTrackGains::unity(), f)
}
fn render_seconds_with_gains(
    rate: u32,
    seconds: f32,
    chunk: usize,
    gains: CinemaTrackGains,
    f: impl Fn(f32) -> [f32; 2],
) -> Vec<[f32; 2]> {
    let mut engine = Cinema::new(rate, 2, 3);
    let pcm: Vec<_> = (0..(rate as f32 * seconds) as usize)
        .flat_map(|i| f(i as f32 / rate as f32))
        .collect();
    let mut frames = vec![];
    for data in pcm.chunks(chunk * 2) {
        engine.push(data, 200, gains, &mut |l, r| frames.push([l, r]));
    }
    frames
}
fn avg(v: &[[f32; 2]]) -> [f32; 2] {
    assert!(!v.is_empty());
    std::array::from_fn(|i| v.iter().map(|x| x[i]).sum::<f32>() / v.len() as f32)
}

#[test]
fn standard_51_side_layout_keeps_the_dolby_side_channels() {
    let layout = Layout::new(6, 0x60f);
    let (left, _) = layout.read(&[0., 0., 0., 0., 1., 0.]);
    let (right, _) = layout.read(&[0., 0., 0., 0., 0., 1.]);
    assert!((left[0] - SIDE_SURROUND_GAIN).abs() < 1e-6 && left[1] == 0.);
    assert!((right[1] - SIDE_SURROUND_GAIN).abs() < 1e-6 && right[0] == 0.);
}

#[test]
fn continuous_side_effect_survives_speech_hold() {
    let frames = render_seconds(48_000, 3.0, 193, |t| {
        let fx = 0.18 * tone(1220., t);
        let voice = speech(t);
        [voice + fx, voice]
    });
    let tail = avg(&frames[160..]);
    eprintln!("cinema continuous side effect={tail:?}");
    assert!(tail[0] > 0.10 && tail[1] < 0.04);
}

#[test]
fn cinema_tracks_can_be_muted_independently() {
    let cases = [(80., 0), (1220., 1), (8000., 2)];
    for (hz, track) in cases {
        let full = render_seconds_with_gains(48_000, 1.5, 193, CinemaTrackGains::unity(), |t| {
            let x = 0.22 * tone(hz, t);
            [x, 0.]
        });
        let mut muted = [1., 1., 1.];
        muted[track] = 0.;
        let muted = render_seconds_with_gains(
            48_000,
            1.5,
            193,
            CinemaTrackGains::from_pct(
                (muted[0] * 100.) as u32,
                (muted[1] * 100.) as u32,
                (muted[2] * 100.) as u32,
            ),
            |t| {
                let x = 0.22 * tone(hz, t);
                [x, 0.]
            },
        );
        let on = avg(&full[12..])[0];
        let off = avg(&muted[12..])[0];
        eprintln!("cinema track {hz}Hz on={on} off={off}");
        assert!(on > 0.05, "频带没有产生足够输出: {hz}Hz on={on}");
        assert!(off < on * 0.2, "关闭第 {track} 条轨没有明显减弱: {hz}Hz on={on} off={off}");
    }
}

#[test]
fn cinema_track_changes_take_effect_without_rebuilding_the_analyzer() {
    let rate = 48_000;
    let pcm: Vec<_> = (0..rate as usize)
        .flat_map(|i| {
            let x = 0.22 * tone(1220., i as f32 / rate as f32);
            [x, 0.]
        })
        .collect();
    let mut engine = Cinema::new(rate, 2, 3);
    let mut on = Vec::new();
    engine.push(&pcm, 200, CinemaTrackGains::unity(), &mut |l, r| on.push([l, r]));
    let mut off = Vec::new();
    engine.push(
        &pcm,
        200,
        CinemaTrackGains::from_pct(100, 0, 100),
        &mut |l, r| off.push([l, r]),
    );
    let on = avg(&on[10..])[0];
    let off = avg(&off[10..])[0];
    assert!(on > 0.05 && off < on * 0.2, "实时中频调节未生效: on={on} off={off}");
}

#[test]
fn centered_speech_is_quiet_and_bass_survives_without_direction_bias() {
    for rate in [8000, 16000, 44100, 48000, 96000, 192000, 384000] {
        let v = render(rate, 351, |t| [speech(t); 2]);
        let bass = render(rate, 719, |t| [0.20 * tone(48., t); 2]);
        let b = avg(&bass[8..]);
        let voice = avg(&v);
        eprintln!("cinema {rate} Hz  voice={voice:?}  bass={b:?}");
        assert!(voice[0] < 0.015 && voice[1] < 0.015);
        assert!(b[0] > 0.35 && (b[0] - b[1]).abs() < 0.001);
        let near_center = render(rate, 311, |t| [speech(t), 0.92 * speech(t)]);
        assert!(avg(&near_center)[0] < 0.03);
    }
}

#[test]
fn effects_keep_their_side_over_dialogue_and_ignore_packet_splits() {
    let scene = |t| {
        let fx = 0.21 * tone(1220., t);
        let voice = speech(t);
        if t < 0.25 {
            [voice + fx, voice]
        } else {
            [voice, voice + fx]
        }
    };
    for rate in [44100, 48000, 96000] {
        let frames = render(rate, 193, scene);
        assert_eq!(frames, render(rate, 50000, scene));
        assert_eq!(frames, render(rate, 1, scene));
        let left = avg(&frames[8..23]);
        let right = avg(&frames[34..]);
        eprintln!("cinema {rate} Hz  voice + left={left:?}  voice + right={right:?}");
        assert!(left[0] > 0.25 && left[1] < 0.03);
        assert!(right[1] > 0.25 && right[0] < 0.03);
    }
}

#[test]
fn anti_phase_is_not_mono_and_a_panned_vowel_is_attenuated() {
    let wide = render(48000, 480, |t| {
        let x = 0.22 * tone(800., t);
        [x, -x]
    });
    let side_voice = render(48000, 480, |t| [speech(t), 0.]);
    let w = avg(&wide[10..]);
    let v = avg(&side_voice[10..]);
    eprintln!("cinema anti-phase={w:?} panned vowel={v:?}");
    assert!(w[0] > 0.35 && w[1] > 0.35);
    assert!(v[0] < w[0] * 0.25 && v[1] < 0.001);
}

#[test]
fn surround_center_is_excluded_but_lfe_and_surrounds_are_routed() {
    for (n, mask) in [(6, 0x3f), (6, 0x60f), (8, 0x63f)] {
        let run = |index| {
            let mut c = Cinema::new(48000, n, mask);
            let mut data = vec![0.; n * 9600];
            for (i, s) in data.chunks_exact_mut(n).enumerate() {
                s[index] = 0.2 * tone(if index == 3 { 50. } else { 350. }, i as f32 / 48000.);
            }
            let mut frames = vec![];
            c.push(&data, 200, CinemaTrackGains::unity(), &mut |l, r| frames.push([l, r]));
            avg(&frames[6..])
        };
        assert_eq!(run(2), [0., 0.]);
        let lfe = run(3);
        assert!(lfe[0] > 0.35 && (lfe[0] - lfe[1]).abs() < 0.001);
        assert!(run(n - 2)[0] > 0.25 && run(n - 2)[1] < 0.01);
        assert!(run(n - 1)[1] > 0.25 && run(n - 1)[0] < 0.01);
    }
}

#[test]
fn mono_silence_reset_and_unknown_channel_layout_are_safe() {
    let mut c = Cinema::new(48000, 1, 4);
    let data: Vec<_> = (0..9600)
        .map(|i| 0.25 * tone(50., i as f32 / 48000.))
        .collect();
    let mut end = [0.; 2];
    c.push(&data, 200, CinemaTrackGains::unity(), &mut |l, r| end = [l, r]);
    assert!(end[0] > 0.35 && (end[0] - end[1]).abs() < 0.001);
    c.push(&[0.; 480], 200, CinemaTrackGains::unity(), &mut |l, r| end = [l, r]);
    assert_eq!(end, [0., 0.]);
    c.push(&data[..479], 200, CinemaTrackGains::unity(), &mut |_, _| panic!("partial output"));
    c.reset();
    c.push(&[0.; 479], 200, CinemaTrackGains::unity(), &mut |_, _| panic!("stale audio"));
    c.push(&[0.], 200, CinemaTrackGains::unity(), &mut |l, r| assert_eq!([l, r], [0., 0.]));
    let mut unknown = Cinema::new(48000, 6, 0);
    unknown.push(&[0., 0., 1., 1., 1., 1.].repeat(4800), 200, CinemaTrackGains::unity(), &mut |l, r| {
        assert_eq!([l, r], [0., 0.])
    });
}

#[test]
fn fractional_hops_keep_time_even_when_silent() {
    for rate in [44_100, 48_000, 88_200, 96_000, 192_000] {
        let mut c = Cinema::new(rate, 2, 3);
        let mut n = 0;
        let pcm = vec![0.; (rate / 100 * 2) as usize];
        for i in 1..=100 {
            c.push(&pcm, 200, CinemaTrackGains::unity(), &mut |_, _| n += 1);
            assert_eq!(n, i, "rate={rate}");
        }
    }
}

#[test]
fn short_impact_at_window_tail_reaches_only_its_side_and_stops() {
    for offset in [0, 211, 432] {
        for side in 0..2 {
            let mut c = Cinema::new(48000, 2, 3);
            let mut pcm = vec![0.; 1920];
            for i in offset..offset + 48 {
                pcm[i * 2 + side] = if i % 2 == 0 { 0.55 } else { -0.55 };
            }
            let mut blocks = vec![];
            c.push(&pcm, 200, CinemaTrackGains::unity(), &mut |l, r| blocks.push([l, r]));
            assert_eq!(blocks.len(), 2);
            assert!(blocks[0][side] > 0.2 && blocks[0][1 - side] == 0.);
            assert_eq!(blocks[1], [0., 0.]);
            for pair in pcm.chunks_exact_mut(2) {
                pair[1 - side] = pair[side];
            }
            c.push(&pcm, 200, CinemaTrackGains::unity(), &mut |l, r| assert_eq!([l, r], [0., 0.]));
        }
    }
}
