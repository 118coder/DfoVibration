//! 2026-12-30 从 audio_haptics/mod.rs 的 finish_tick 拆出会话路由与输出。
//! A/B/C 在声道折叠后按包更新，D 与 E 分别处理原始 PCM，按各自的完整窗口发布。
//! 所有模式都在同一出口检查配置代次、马达倍率、停机和占空比。

use super::{
    cinema::{Cinema, CinemaTrackGains},
    dsp::{Analyzer, FrameOut},
    mapping::EngineParams,
};
use crate::state::audio_state::{AUDIO_ALGO_D, AUDIO_ALGO_E};
use crate::state::{AUDIO_STATUS_RUNNING, AUDIO_STATUS_WAIT_SOUND, AppState, AudioHapState};
use crate::vibration::output::{Contribution, DutyGuard, Epoch, scale_d_output};
use std::sync::atomic::Ordering;

/// D 不做下混/声像。只在前两个声道上判定状态栏的 RMS，有明确声音时提前退出。
fn stereo_has_signal(data: &[f32], channels: usize) -> bool {
    let frames = (data.len() / channels).max(1) as f32;
    let (mut l, mut r) = (0.0, 0.0);
    for f in data.chunks_exact(channels) {
        l += f[0] * f[0];
        let right = if channels == 1 { f[0] } else { f[1] };
        r += right * right;
        if l + r > frames * 1e-10 {
            return true;
        }
    }
    (l / frames).sqrt() + (r / frames).sqrt() > 1e-5
}

enum Route {
    Spectral(Box<Analyzer>),
    Xbox(Box<Analyzer>),
    Cinema(Box<Cinema>),
}

pub(super) struct Pipeline {
    channels: usize,
    route: Route,
}

impl Pipeline {
    pub(super) fn new(rate: u32, channels: usize, mask: u32, mode: u8, test: bool) -> Self {
        let standard = || Box::new(Analyzer::with_test(rate as f32, mode, test));
        let route = match mode {
            AUDIO_ALGO_E => Route::Cinema(Box::new(Cinema::new(rate, channels, mask))),
            AUDIO_ALGO_D => Route::Xbox(standard()),
            _ => Route::Spectral(standard()),
        };
        Self { channels, route }
    }

    pub(super) fn is_xbox(&self) -> bool {
        matches!(self.route, Route::Xbox(_))
    }

    pub(super) fn clear_input(&mut self, keep_calibration: bool) {
        match &mut self.route {
            Route::Spectral(a) | Route::Xbox(a) => a.clear_input(keep_calibration),
            Route::Cinema(c) => c.reset(),
        }
    }

    pub(super) fn calibrating(&self) -> bool {
        matches!(&self.route,Route::Spectral(a) if a.calibrating())
    }

    pub(super) fn finish_tick(
        &mut self,
        state: &AppState,
        data: &[f32],
        params: &EngineParams,
        audio_epoch: Epoch,
        config_token: u64,
        duty_guard: &mut DutyGuard,
        meter: &mut Meter,
    ) {
        let ah = &state.audio_hap;
        if !ah.audio_config_stable(config_token) || state.should_exit() {
            return;
        }
        let now = crate::vibration::now_ms_u64();
        let motor_token = ah.motor_config_token();
        if !ah.motor_config_stable(motor_token) {
            return;
        }
        let ml = state.vibration_motor_l_gain.load(Ordering::Relaxed);
        let mr = state.vibration_motor_r_gain.load(Ordering::Relaxed);
        let ch = self.channels;
        let force = self.is_xbox();
        if force && data.is_empty() {
            duty_guard.apply(now, Contribution::ZERO);
            ah.publish_audio_idle_block(audio_epoch, config_token);
        }
        // 只有 D 需要连相同电平都强制发送。E 仍逐窗提交，由仲裁对重复输出去重。
        let mut emit = |left, right| {
            if state.should_exit() {
                return;
            }
            let value = scale_d_output(left, right, params.master, params.low, params.high, ml, mr);
            let value = duty_guard.apply(crate::vibration::now_ms_u64(), value);
            let _ =
                ah.submit_audio_block_checked(audio_epoch, value, force, config_token, motor_token);
        };
        let (out, signal) = match &mut self.route {
            Route::Xbox(a) => (
                a.process_d_pcm_with_callback(params, data, ch, &mut emit),
                stereo_has_signal(data, ch),
            ),
            Route::Cinema(c) => c.push(
                data,
                params.mask_threshold,
                CinemaTrackGains::from_pct(
                    params.cinema_low_gain,
                    params.cinema_mid_gain,
                    params.cinema_high_gain,
                ),
                &mut emit,
            ),
            Route::Spectral(a) => {
                let ((pl, pr), signal) = a.push_interleaved(data, ch);
                a.set_pan(pl, pr);
                let mut out = a.process(now, params);
                out.level_l = (out.level_l * pl).clamp(0., 1.);
                out.level_r = (out.level_r * pr).clamp(0., 1.);
                // A/B/C 已在算法内应用用户增益，此处只乘设备倍率。
                let value = scale_d_output(out.level_l, out.level_r, 100, 100, 100, ml, mr);
                let value = duty_guard.apply(now, value);
                let _ = ah.submit_audio_block_checked(
                    audio_epoch,
                    value,
                    false,
                    config_token,
                    motor_token,
                );
                (out, signal)
            }
        };
        if !ah.audio_config_stable(config_token) || state.should_exit() {
            return;
        }
        meter.record(ah, now, signal, out, params, config_token);
    }
}

#[derive(Default)]
pub(super) struct Meter {
    last_onset_ms: u64,
    previous: [f32; 2],
    last_interval_log: u64,
}

impl Meter {
    fn record(
        &mut self,
        ah: &AudioHapState,
        now: u64,
        signal: bool,
        out: FrameOut,
        params: &EngineParams,
        config_token: u64,
    ) {
        let (level_l, level_r) = if matches!(params.algorithm_mode, AUDIO_ALGO_D | AUDIO_ALGO_E) {
            let master = params.master as f32 / 100.;
            (
                (out.level_l * master * (params.low as f32 / 100.)).clamp(0., 1.),
                (out.level_r * master * (params.high as f32 / 100.)).clamp(0., 1.),
            )
        } else {
            (out.level_l, out.level_r)
        };
        /* ★v24.51: "运行中" 必须真有信号。旧实现无条件写 RUNNING, 导致"引擎正常"
         * 的假象 —— 实际 out 恒 0, 日志里连 [XW] NO-PAD 都不会出现。 */
        ah.status.store(
            if signal {
                AUDIO_STATUS_RUNNING
            } else {
                AUDIO_STATUS_WAIT_SOUND
            },
            Ordering::Relaxed,
        );

        // 电平从低跳到高视为一次起振，只能反映相邻起振间隔。
        let [prev_l, prev_r] = self.previous;
        self.previous = [level_l, level_r];
        let hit = (level_l > 0.30 && prev_l <= 0.15) || (level_r > 0.30 && prev_r <= 0.15);
        if hit {
            let interval = now.saturating_sub(self.last_onset_ms);
            if self.last_onset_ms != 0
                && interval <= 200
                && now.saturating_sub(self.last_interval_log) > 1000
            {
                self.last_interval_log = now;
                crate::vibration::vib_log(&format!("[AUDIO] 相邻起振间隔 {interval}ms"));
            }
            self.last_onset_ms = now;
        }

        // 校准结果 (引擎产出建议门槛; GUI 取走后写入滑条)
        if let Some(v) = out.calibrated {
            if ah.publish_calibration_result(v, config_token) {
                crate::vibration::vib_log(&format!(
                    "[AUDIO] 屏蔽校准完成: 建议门槛 {v} (音频页可一键应用)"
                ));
            }
        }

        // 遥测 (GUI 读; 拿不到锁就跳过, 不阻塞引擎)
        if let Ok(mut t) = ah.telemetry.try_lock() {
            t.bands = out.bands;
            t.band_peak = out.band_peak;
            t.level_l = level_l;
            t.level_r = level_r;
            t.mode = out.mode;
            t.noise_floor = out.noise_floor;
            t.transient = out.transient;
            t.threshold_eff = out.threshold_eff;
            t.smart_active = out.smart_active;
            t.smart_proximity = out.smart_proximity;
            t.smart_pitch = out.smart_pitch;
            t.smart_duration_ms = out.smart_duration_ms;
            t.c_active = out.c_active;
            t.c_music = out.c_music;
            t.c_conf = out.c_conf;
            t.c_music_state = out.c_music_state;
            t.c_beat_lock = out.c_beat_lock;
            t.c_event_state = out.c_event_state;
            t.c_degraded = out.c_degraded;
            if hit {
                t.last_onset_ms = now;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{AppConfig, AudioHapticsConfig};
    use crate::vibration::output::OutputSink;
    use std::sync::{Arc, Mutex};

    #[derive(Default, Clone)]
    struct Trace(Arc<Mutex<Vec<Contribution>>>);
    impl OutputSink for Trace {
        fn write(&self, frame: Contribution, _: bool) -> bool {
            self.0.lock().unwrap().push(frame);
            true
        }
    }

    #[test]
    fn cinema_packets_reach_the_sink_with_one_gain_chain_and_no_stale_restart() {
        let mut state = AppState::new(AppConfig::default()).unwrap();
        let trace = Trace::default();
        state.audio_hap.set_output_sink(Box::new(trace.clone()));
        let ah = &state.audio_hap;
        let mut cfg = AudioHapticsConfig {
            enabled: true,
            audio_algorithm_mode: Some("e".into()),
            hybrid_enabled: true,
            master_gain_pct: 80,
            low_gain_pct: 75,
            high_gain_pct: 0,
            mask_threshold: 200,
            ..Default::default()
        };
        ah.apply_config(&cfg);
        state.vibration_motor_l_gain.store(50, Ordering::Relaxed);
        let epoch = ah.audio_output_epoch();
        let token = ah.audio_config_token();
        let params = EngineParams::load(ah);
        let mut engine = Pipeline::new(48000, 2, 3, params.algorithm_mode, false);
        let mut meter = Meter::default();
        let mut guard = DutyGuard::new();
        let pcm: Vec<f32> = (0..4800)
            .flat_map(|i| {
                let x = 0.15 * (i as f32 * std::f32::consts::TAU * 48. / 48000.).sin();
                [x, x]
            })
            .collect();
        let mut tick = |data: &[f32]| {
            engine.finish_tick(&state, data, &params, epoch, token, &mut guard, &mut meter)
        };
        tick(&pcm[..478]);
        assert!(trace.0.lock().unwrap().is_empty());
        tick(&pcm[478..]);
        let last = *trace.0.lock().unwrap().last().unwrap();
        assert!(last.left > 3000);
        assert_eq!(last.right, 0);
        let level = ah.telemetry.lock().unwrap().level_l;
        assert_eq!(last.left, (level * 0.5 * 65535.) as u16);
        let mut reference = Cinema::new(48000, 2, 3);
        let raw = reference
            .push(
                &pcm,
                200,
                CinemaTrackGains::from_pct(
                    crate::config::DEFAULT_CINEMA_LOW_GAIN_PCT,
                    crate::config::DEFAULT_CINEMA_MID_GAIN_PCT,
                    crate::config::DEFAULT_CINEMA_HIGH_GAIN_PCT,
                ),
                &mut |_, _| {},
            )
            .0;
        assert_eq!(
            last,
            scale_d_output(raw.level_l, raw.level_r, 80, 75, 0, 50, 100)
        );
        tick(&[0.; 960]);
        assert_eq!(*trace.0.lock().unwrap().last().unwrap(), Contribution::ZERO);
        tick(&pcm);
        cfg.enabled = false;
        ah.apply_config(&cfg);
        let stopped = trace.0.lock().unwrap().len();
        tick(&pcm);
        assert_eq!(trace.0.lock().unwrap().len(), stopped);
        assert_eq!(*trace.0.lock().unwrap().last().unwrap(), Contribution::ZERO);
    }
}
