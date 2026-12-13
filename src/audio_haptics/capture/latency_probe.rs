//! 无 WASAPI、无马达。Windows 事件是真实的，包就绪、字节源、最终 sink 是夹具。
//! 同一版解码/DSP/仲裁，单独比较定时每拍一包与生产 Clock 策略。不是声卡或手柄延迟。
use super::*;
use crate::audio_haptics::{
    dsp::Analyzer,
    finish_tick,
    mapping::EngineParams,
    pcm::{Packet, SampleKind},
};
use crate::config::{AppConfig, AudioHapticsConfig};
use crate::state::{AppState, audio_state::AUDIO_ALGO_D};
use crate::vibration::output::{Contribution, DutyGuard, OutputSink};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::thread;

struct Sink(Arc<Mutex<Option<Instant>>>);
impl OutputSink for Sink {
    fn write(&self, _: Contribution, _: bool) -> bool {
        *self.0.lock().unwrap() = Some(Instant::now());
        true
    }
}
fn summary(mut v: Vec<u64>) -> Value {
    v.sort_unstable();
    let p = |n: usize| v[(v.len() * n).div_ceil(100) - 1];
    json!({"n":v.len(),"p50_ns":p(50),"p95_ns":p(95),"p99_ns":p(99),"max_ns":v.last()})
}

fn run(mode: u8, events: bool) -> Value {
    const N: usize = 160;
    let d = mode == AUDIO_ALGO_D;
    let period = Duration::from_millis(if d { 8 } else { 10 });
    let mut state = AppState::new(AppConfig::default()).unwrap();
    let written = Arc::new(Mutex::new(None));
    state
        .audio_hap
        .set_output_sink(Box::new(Sink(written.clone())));
    let mut cfg = AudioHapticsConfig::default();
    cfg.enabled = true;
    cfg.audio_algorithm_mode = Some(((b'a' + mode) as char).to_string());
    cfg.hybrid_enabled = false;
    cfg.separation_test.set(mode, true);
    state.audio_hap.apply_config(&cfg);
    let state = Arc::new(state);
    let ah = &state.audio_hap;
    let epoch = ah.audio_output_epoch();
    let token = ah.audio_config_token();
    let mut an = Analyzer::with_test(48000.0, mode, true);
    let mut guard = DutyGuard::new();
    let (mut onset, mut log) = (0, 0);
    let mut pcm = Packet::new(SampleKind::F32, 48000, 2);
    let bytes: Vec<Vec<u8>> = (0..N)
        .map(|k| {
            let amp = if k % 7 < 2 {
                0.52
            } else {
                0.025 + (k % 5) as f32 * 0.01
            };
            (0..if d { 384 } else { 480 })
                .flat_map(|i| {
                    let t = (i + 17 * k) as f32;
                    let x = amp * (0.71 * (t * 0.017).sin() + 0.29 * (t * 0.31).cos());
                    [x, x * 0.72].into_iter().flat_map(f32::to_le_bytes)
                })
                .collect()
        })
        .collect();
    let ready = Arc::new(Ready::new().unwrap());
    let q = Arc::new(Mutex::new(VecDeque::<(usize, Instant)>::with_capacity(N)));
    let (mut total, mut to_sink, mut wait) = (
        Vec::with_capacity(N),
        Vec::with_capacity(N),
        Vec::with_capacity(N),
    );
    let mut max_depth = 0;
    let t0 = Instant::now();
    let mut clock = Clock::new(t0);
    let mut poll = t0;
    let tx = q.clone();
    let wake = ready.clone();
    let producer = thread::spawn(move || {
        for i in 0..N {
            // 缓慢扫过整个轮询相位；每 32 包最后 3 包一并到达，模拟合并唤醒。
            let slot = i + (i % 32).saturating_sub(28).min(1) * (31 - i % 32);
            let due = t0
                + Duration::from_millis(2)
                + (period + Duration::from_micros(1300)) * slot as u32;
            thread::sleep(due.saturating_duration_since(Instant::now()));
            tx.lock().unwrap().push_back((i, Instant::now()));
            if events {
                unsafe { windows::Win32::System::Threading::SetEvent(wake.handle()) }.unwrap();
            }
        }
    });
    while total.len() < N {
        assert!(t0.elapsed() < Duration::from_secs(12), "采集线程未前进");
        let item = {
            let mut q = q.lock().unwrap();
            max_depth = max_depth.max(q.len());
            q.pop_front()
        };
        let read = Instant::now();
        let step = !events || clock.observe(read, period, item.is_some());
        if let Some((k, arrived)) = item {
            assert_eq!(k, total.len(), "不得调换、丢包或重复");
            assert!(step);
            wait.push(read.duration_since(arrived).as_nanos() as u64);
            *written.lock().unwrap() = None;
            let params = EngineParams::load(ah);
            assert_eq!(params.algorithm_mode, mode);
            pcm.bytes.clear();
            pcm.bytes.extend(bytes[k].iter().copied());
            let data = pcm.decode().unwrap();
            let (pan, signal) = if d {
                ((1.0, 1.0), super::super::stereo_has_signal(data, 2))
            } else {
                an.push_interleaved(data, 2)
            };
            finish_tick(
                &state,
                &mut an,
                &pan,
                signal,
                d.then_some((data, 2)),
                &mut onset,
                &mut log,
                &params,
                epoch,
                token,
                &mut guard,
            );
            total.push(arrived.elapsed().as_nanos() as u64);
            if let Some(at) = *written.lock().unwrap() {
                to_sink.push(at.duration_since(arrived).as_nanos() as u64);
            }
        } else if d && step {
            finish_tick(
                &state,
                &mut an,
                &(1.0, 1.0),
                false,
                None,
                &mut onset,
                &mut log,
                &EngineParams::load(ah),
                epoch,
                token,
                &mut guard,
            );
        }
        if events {
            let more = !q.lock().unwrap().is_empty();
            clock.wait(Some(&ready), more);
        } else {
            // 取更保守的绝对节拍轮询作为对照，不将旧版 ABC 的累积睡眠漂移算作收益。
            poll += period;
            let now = Instant::now();
            if poll <= now {
                poll = now + period;
            }
            thread::sleep(poll - now);
        }
    }
    producer.join().unwrap();
    assert!(!to_sink.is_empty());
    if d {
        assert_eq!(to_sink.len(), N);
    }
    json!({"mode":(b'A'+mode)as char,"events":events,"max_queue":max_depth,"ready_to_read":summary(wait),"ready_to_return":summary(total),"distinct_or_forced_writes":summary(to_sink)})
}

#[test]
#[ignore = "手动计时：受主机调度影响，CI 不限制墙钟时间"]
fn audio_latency_probe() {
    for mode in 1..=3 {
        let flip = std::env::var_os("SORAHK_REVERSE_PROBE").is_some() ^ (mode == 2);
        for events in [flip, !flip] {
            println!("AUDIO_TIMINGS={}", run(mode, events));
        }
    }
}
