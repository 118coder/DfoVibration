//! 独立 Xbox 生产 crate 集成测试；2026-12-06。
//! 直接调用 sorahk 类型，不复制流水线；core 机器码基线复用已核对的 kick 序列。

use sorahk::audio_haptics::xbox_original::XboxChannel;
use sorahk::haptics_xbox::config::{Config, ConfigError, InputSource, CONFIG_FILE_NAME};
use sorahk::haptics_xbox::pipeline::{CapturePacket, FrameOutput, OutputKind, Pipeline, PipelineError, RING_CAPACITY, SILENT_SAMPLE};

fn audio(pipeline: &mut Pipeline, frames: &[[f32; 2]]) -> Vec<FrameOutput> {
    let mut outputs = Vec::new();
    pipeline.capture_wake([CapturePacket::Audio(frames)], |o| outputs.push(o)).unwrap();
    outputs
}
fn idle(pipeline: &mut Pipeline) -> Vec<FrameOutput> {
    let mut outputs = Vec::new();
    pipeline.capture_wake([], |o| outputs.push(o)).unwrap();
    outputs
}
fn rms(frames: &[[f32; 2]]) -> [f32; 2] {
    let mut sums = [0.0f32; 2];
    for frame in frames {
        sums[0] += frame[0] * frame[0];
        sums[1] += frame[1] * frame[1];
    }
    [(sums[0] / frames.len() as f32).sqrt(), (sums[1] / frames.len() as f32).sqrt()]
}

#[test]
fn defaults_and_toml_preserve_native_values() {
    let c = Config::default();
    assert_eq!(CONFIG_FILE_NAME, "HapticsXbox.toml");
    assert_eq!(c.source, InputSource::Process { pid: 0, name: "DFO.exe".into() });
    assert_eq!(c.period_ms, 8);
    assert_eq!(c.params.deadzone.to_bits(), 0.095f32.to_bits());
    assert_eq!(c.motor_gain, 1.0);
    assert_eq!(c.vib_multiplier, 1.0);
    assert!(c.enable_left && c.enable_right && !c.trace);
    let text = c.to_toml().unwrap();
    assert!(!text.contains("running") && !text.contains("started"));
    assert_eq!(Config::from_toml(&text).unwrap(), c);
    assert_eq!(Config::from_toml("").unwrap(), c);
    let p = c.params.to_xbox_params();
    assert_eq!((p.reserved_48, p.reserved_52, p.reserved_56, p.reserved_60, p.reserved_64), (0.0, 0, 0.0, 0, 0.0));
}

#[test]
fn imports_exact_conf_and_rejects_unsupported_or_invalid_settings() {
    let c = Config::import_original_conf("other.gain=99\nxbox.deadzone=.095\nxbox.gain=1.234567\nxbox.output_gate=17\nxbox.gamma=1.43\nxbox.attack_ms=2.5\nxbox.release_ms=33\nxbox.kick=190\nxbox.kick_ms=15\nxbox.adaptive_floor=.2\nxbox.transient_focus=.3\nxbox.fatigue_protect=.4\nxbox.background_protect=.5\nxbox.max_output=241\nxbox.motor_gain=.7\nxbox.vib_multiplier=.9\nxbox.enable_left=false\nxbox.auto_calibrate=false\n").unwrap();
    assert_eq!(c.params.deadzone.to_bits(), 0.095f32.to_bits());
    assert_eq!(c.params.gain.to_bits(), 1.234567f32.to_bits());
    assert_eq!(c.params.output_gate, 17);
    assert_eq!(c.params.gamma, 1.43);
    assert_eq!(c.params.attack_ms, 2.5);
    assert_eq!(c.params.release_ms, 33.0);
    assert_eq!(c.params.kick, 190);
    assert_eq!(c.params.kick_ms, 15.0);
    assert_eq!(c.params.adaptive_floor, 0.2);
    assert_eq!(c.params.transient_focus, 0.3);
    assert_eq!(c.params.fatigue_protect, 0.4);
    assert_eq!(c.params.background_protect, 0.5);
    assert_eq!(c.params.max_output, 241);
    assert_eq!((c.motor_gain, c.vib_multiplier, c.enable_left), (0.7, 0.9, false));
    assert_eq!(Config::from_toml(&c.to_toml().unwrap()).unwrap(), c);
    assert_eq!(Config::import_original_conf("[xbox]\ndeadzone=.095").unwrap().params.deadzone, 0.095);
    for text in ["xbox.auto_calibrate=true", "xbox.gpack=test", "gpack=test", "xbox.unknown=1"] {
        assert!(matches!(Config::import_original_conf(text), Err(ConfigError::Unsupported(_))), "{text}");
    }
    for text in ["xbox.deadzone=nope", "xbox.deadzone=NaN", "xbox.deadzone=.1\nxbox.deadzone=.2"] {
        assert!(Config::import_original_conf(text).is_err(), "{text}");
    }
    assert!(Config::from_toml("period_ms=0").is_err());
    assert!(Config::from_toml("motor_gain=nan").is_err());
    assert!(Config::from_toml("auto_calibrate=true").is_err());
}

#[test]
fn exact_383_plus_one_boundary_and_independent_lr() {
    let c = Config::default();
    let mut p = Pipeline::new(c.clone(), 48000).unwrap();
    assert!(audio(&mut p, &vec![[0.5, 0.0]; 383]).is_empty());
    assert_eq!(p.partial_frames(), 383);
    let out = audio(&mut p, &[[0.5, 0.0]]);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].rms, [0.5, 0.0]);
    assert_eq!(out[0].sequence, 1);
    assert_eq!(out[0].pad_mask, 1);
    let value = XboxChannel::default().step(0.5, 125.0, &c.params.to_xbox_params());
    assert_eq!(out[0].u8, [value, 0]);
    assert_eq!(out[0].u16, [(value as f32 / 255.0 * 65535.0) as u16, 0]);
    let mut p = Pipeline::new(c, 48000).unwrap();
    assert_eq!(audio(&mut p, &vec![[0.0, 0.5]; 384])[0].u8, [0, value]);
}

#[test]
fn every_block_is_emitted_including_original_machine_code_kick_sequence() {
    let mut p = Pipeline::new(Config::default(), 48000).unwrap();
    let mut frames = vec![[0.0; 2]; 384 * 50];
    frames.extend(vec![[0.25, 0.0]; 384 * 6]);
    let out = audio(&mut p, &frames);
    assert_eq!(out.len(), 56);
    assert!(out[..50].iter().all(|o| o.u8 == [0; 2]));
    assert_eq!(out[50..].iter().map(|o| o.u8[0]).collect::<Vec<_>>(), [180, 180, 87, 92, 95, 96]);
    for (i, event) in out.iter().enumerate() {
        assert_eq!(event.sequence, i as u64 + 1);
        assert_eq!(event.kind, OutputKind::Block);
        assert_eq!(event.u8[1], 0);
    }
}

#[test]
fn overflow_drops_old_after_all_packets_before_any_processing() {
    let mut p = Pipeline::new(Config::default(), 48000).unwrap();
    let first = vec![[1.0, 0.0]; 384];
    let retained = vec![[0.0, 0.25]; RING_CAPACITY];
    let mut out = Vec::new();
    p.capture_wake([CapturePacket::Audio(&first), CapturePacket::Audio(&retained)], |o| out.push(o)).unwrap();
    assert_eq!(p.dropped_frames(), 384);
    assert_eq!(out.len(), RING_CAPACITY / 384);
    assert!(out.iter().all(|o| o.rms == [0.0, 0.25] && o.u8[0] == 0));
    assert_eq!(p.queued_frames(), 0);
    assert_eq!(p.partial_frames(), 0);
}

#[test]
fn idle_once_freezes_partial_and_core_but_silent_and_pcm_zero_advance() {
    let config = Config::default();
    let mut p = Pipeline::new(config.clone(), 48000).unwrap();
    let mut reference = Pipeline::new(config.clone(), 48000).unwrap();
    audio(&mut p, &vec![[0.5, 0.25]; 500]);
    audio(&mut reference, &vec![[0.5, 0.25]; 500]);
    let before = p.core_states();
    assert_eq!(p.partial_frames(), 116);
    let event = idle(&mut p);
    assert_eq!(event.len(), 1);
    assert_eq!(event[0].kind, OutputKind::Idle);
    assert_eq!(event[0].u16, [0, 0]);
    for _ in 0..100 { assert!(idle(&mut p).is_empty()); }
    assert_eq!(p.core_states(), before);
    assert_eq!(p.partial_frames(), 116);
    let after = audio(&mut p, &vec![[0.25, 0.0]; 268]);
    let expected = audio(&mut reference, &vec![[0.25, 0.0]; 268]);
    assert_eq!(after[0].rms, expected[0].rms);
    assert_eq!(after[0].u8, expected[0].u8);
    assert_eq!(p.core_states(), reference.core_states());
    assert_eq!(idle(&mut p).len(), 1);

    let mut silent = Pipeline::new(config.clone(), 48000).unwrap();
    let mut out = Vec::new();
    silent.capture_wake([CapturePacket::Silent { frames: 384 }], |o| out.push(o)).unwrap();
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].kind, OutputKind::Block);
    assert_eq!(out[0].rms, rms(&vec![[SILENT_SAMPLE; 2]; 384]));
    assert!(out[0].rms[0] > 0.0);
    let mut zeros = Pipeline::new(config, 48000).unwrap();
    assert_eq!(audio(&mut zeros, &vec![[0.0; 2]; 384])[0].rms, [0.0; 2]);
    assert_ne!(silent.core_states(), zeros.core_states());
}

#[test]
fn integer_phase_linear_resampling_has_known_24k_weights() {
    let config = Config::default();
    let input: Vec<_> = (0..192).map(|i| [i as f32 / 256.0, (191 - i) as f32 / 512.0]).collect();
    // 24k -> 48k: 首帧重复；其后依次 midpoint/current，无浮点相位漂移。
    let mut expected = Vec::new();
    expected.extend([input[0]; 2]);
    for pair in input.windows(2) {
        expected.push([pair[0][0] + (pair[1][0] - pair[0][0]) * 0.5, pair[0][1] + (pair[1][1] - pair[0][1]) * 0.5]);
        expected.push(pair[1]);
    }
    let mut p = Pipeline::new(config.clone(), 24000).unwrap();
    let out = audio(&mut p, &input);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].rms, rms(&expected));
    let mut direct = Pipeline::new(config, 48000).unwrap();
    assert_eq!(out, audio(&mut direct, &expected));
}

#[test]
fn resample_packet_partition_and_empty_wakes_do_not_change_sequence() {
    for rate in [8000u32, 44100, 48000, 96000] {
        let signal: Vec<_> = (0..rate / 10).map(|i| [((i * 13) % 127) as f32 / 128.0, ((i * 7) % 31) as f32 / 32.0]).collect();
        let mut whole = Pipeline::new(Config::default(), rate).unwrap();
        let expected = audio(&mut whole, &signal);
        assert_eq!(expected.len(), 12);
        assert_eq!(whole.partial_frames(), 192);
        let mut split = Pipeline::new(Config::default(), rate).unwrap();
        let mut actual = Vec::new();
        for chunk in signal.chunks(37) { actual.extend(audio(&mut split, chunk)); }
        assert_eq!(actual, expected, "source rate {rate}");
        assert_eq!(split.core_states(), whole.core_states());
        assert_eq!(split.partial_frames(), whole.partial_frames());
    }
}

#[test]
fn params_multiplier_and_motor_enables_follow_direct_core_without_reset() {
    let mut config = Config::default();
    config.motor_gain = 0.713;
    config.vib_multiplier = 0.823;
    let mut p = Pipeline::new(config.clone(), 48000).unwrap();
    let mut cores = [XboxChannel::default(); 2];
    for i in 0..6 {
        if i == 2 {
            config.params.deadzone = 0.0173;
            config.params.gamma = 0.8;
            config.params.attack_ms = 0.0;
            p.update_config(config.clone(), |_| panic!("参数变化不应合成发送事件")).unwrap();
        }
        let input = [0.125 * (i + 1) as f32, 0.25];
        let out = audio(&mut p, &vec![input; 384]);
        let params = config.params.to_xbox_params();
        let expected = [cores[0].step(input[0], 125.0, &params), cores[1].step(input[1], 125.0, &params)];
        assert_eq!(out[0].u8, expected);
        assert_eq!(out[0].u16, expected.map(|v| (v as f32 / 255.0 * (0.713f32 * 0.823f32) * 65535.0) as u16));
    }
    let before = p.core_states();
    config.enable_left = false;
    let mut disabled = Vec::new();
    p.update_config(config, |o| disabled.push(o)).unwrap();
    assert_eq!(disabled.len(), 1);
    assert_eq!(disabled[0].kind, OutputKind::DisabledMotors);
    assert_eq!(disabled[0].u16[0], 0);
    assert!(disabled[0].u16[1] > 0);
    assert_eq!(p.core_states(), before);
    let out = audio(&mut p, &vec![[0.5; 2]; 384]);
    assert!(out[0].u8[0] > 0);
    assert_eq!(out[0].u16[0], 0);
}

#[test]
fn disabled_old_pads_and_stop_emit_exact_zero_masks_and_sequence() {
    let mut c = Config::default();
    c.pads = [true, false, true, false];
    let mut p = Pipeline::new(c.clone(), 48000).unwrap();
    let mut events = audio(&mut p, &vec![[0.5; 2]; 384]);
    c.pads = [false, true, true, false];
    p.update_config(c, |o| events.push(o)).unwrap();
    events.extend(audio(&mut p, &vec![[0.25; 2]; 384]));
    p.enqueue_packet(CapturePacket::Audio(&[[1.0; 2]; 20])).unwrap();
    p.stop(|o| events.push(o));
    p.stop(|_| panic!("stop 必须幂等"));
    p.finish_wake(|_| panic!("stop 后不能发送采样块"));
    assert_eq!(events.iter().map(|o| (o.sequence, o.kind, o.pad_mask)).collect::<Vec<_>>(), [
        (1, OutputKind::Block, 0b0101), (2, OutputKind::DisabledPads, 0b0001),
        (3, OutputKind::Block, 0b0110), (4, OutputKind::Stop, 0b0110),
    ]);
    assert_eq!(events[1].u16, [0; 2]);
    assert_eq!(events[3].u16, [0; 2]);
    assert_eq!(p.queued_frames(), 0);
    assert_eq!(p.partial_frames(), 0);
    assert_eq!(p.enqueue_packet(CapturePacket::Silent { frames: 384 }), Err(PipelineError::Stopped));
}

#[test]
fn downsampling_without_a_target_frame_is_idle_and_keeps_phase() {
    let mut p = Pipeline::new(Config::default(), 96000).unwrap();
    let first = audio(&mut p, &[[0.25; 2]]);
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].kind, OutputKind::Idle);
    let state = p.core_states();
    assert!(idle(&mut p).is_empty());
    assert_eq!(p.core_states(), state);
    // 第二个源帧使用上次整数余数生成一个48k帧，不能因idle清相位。
    assert!(audio(&mut p, &[[0.5; 2]]).is_empty());
    assert_eq!(p.partial_frames(), 1);
    assert_eq!(idle(&mut p).len(), 1);
    let out = audio(&mut p, &vec![[0.5; 2]; 766]);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].rms, [0.5; 2]);
}

#[test]
fn invalid_updates_and_samples_are_explicit_and_preserve_existing_state() {
    assert!(matches!(Pipeline::new(Config::default(), 0), Err(PipelineError::InvalidSourceRate)));
    let mut p = Pipeline::new(Config::default(), 48000).unwrap();
    p.enqueue_packet(CapturePacket::Audio(&[[0.5; 2]; 10])).unwrap();
    assert_eq!(p.enqueue_packet(CapturePacket::Audio(&[[0.5; 2], [f32::NAN, 0.0]])), Err(PipelineError::NonFiniteSample));
    assert_eq!(p.queued_frames(), 10);
    let mut c = p.config().clone();
    c.source = InputSource::Desktop;
    assert_eq!(p.update_config(c, |_| panic!()), Err(PipelineError::RestartRequired));
    let mut c = p.config().clone();
    c.period_ms = 16;
    assert_eq!(p.update_config(c, |_| panic!()), Err(PipelineError::RestartRequired));
    assert_eq!(p.config(), &Config::default());
}

#[test]
fn non_default_period_uses_matching_block_size_and_core_rate() {
    let mut c = Config::default();
    c.period_ms = 4;
    let mut p = Pipeline::new(c.clone(), 48000).unwrap();
    let out = audio(&mut p, &[[0.25; 2]; 192]);
    let expected = XboxChannel::default().step(0.25, 250.0, &c.params.to_xbox_params());
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].u8, [expected; 2]);
}
