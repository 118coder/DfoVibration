//! 无钩子、无系统按键、无设备。真实入口→WorkerPool→turbo_worker，唯一输出是内存暂停标志。
//! cargo test --profile iter --bin sorahk keyboard::latency_tests::input_latency_probe -- --ignored --nocapture --test-threads=1
use super::*;
use crate::config::{AppConfig, KeyMapping};
use crate::state::SequenceCtl;
use serde_json::json;

fn control(trigger: &str) -> KeyMapping {
    KeyMapping {
        trigger_key: trigger.into(),
        target_keys: smallvec::smallvec!["KeySequencePause".to_string()],
        turbo_enabled: false,
        ..Default::default()
    }
}
fn summary(mut ns: Vec<u64>) -> serde_json::Value {
    ns.sort_unstable();
    let p = |n: usize| ns[(ns.len() * n).div_ceil(100).saturating_sub(1)];
    json!({"n":ns.len(), "p50_ns":p(50), "p95_ns":p(95), "p99_ns":p(99), "max_ns":ns.last()})
}

#[test]
#[ignore = "独占计时，在单独进程运行；不是 CI 的墙钟门禁"]
fn input_latency_probe() {
    let mut cfg = AppConfig::default();
    cfg.mappings = vec![control("F9")];
    let mut pair = (0, 0);
    'build: for a in b'A'..=b'Y' {
        for b in (a + 1)..=b'Y' {
            cfg.mappings
                .push(control(&format!("{}+{}+Z", a as char, b as char)));
            if cfg.mappings.len() == 201 {
                pair = (a as u32, b as u32);
                break 'build;
            }
        }
    }
    // 只使用普通字母，组合键的修饰键释放列表保证为空。
    assert_eq!(cfg.mappings.len(), 201);
    let started = Instant::now();
    let state = Arc::new(AppState::new(cfg).unwrap());
    let setup_ns = started.elapsed().as_nanos() as u64;
    let (a, b) = pair;
    const F9: u32 = 0x78;
    const Z: u32 = b'Z' as u32;
    for dev in [
        InputDevice::Keyboard(F9),
        InputDevice::KeyCombo(vec![a, b, Z]),
    ] {
        let map = state.get_input_mapping(&dev).unwrap();
        assert!(
            matches!(map.sequence_ctl, Some(SequenceCtl::Pause))
                && map.sequence.is_none()
                && map.release_action.is_none()
        );
    }
    let (mouse, _unused) = channel();
    let (tx, rx) = channel();
    let mut pool = WorkerPool::new(1, state.clone(), mouse);
    pool.add_worker(tx);
    state.set_worker_pool(Arc::new(pool));
    let st = state.clone();
    let h = thread::spawn(move || KeyboardHook::turbo_worker(0, st, rx));
    let measure = |key: u32| {
        state.sequence_paused.store(false, Ordering::Relaxed);
        let t = Instant::now();
        assert!(
            state.handle_key_event(WM_KEYDOWN, key),
            "未通过按键入口门控"
        );
        let hook = t.elapsed().as_nanos() as u64;
        while !state.sequence_paused.load(Ordering::Relaxed) {
            assert!(t.elapsed() < Duration::from_secs(2), "未收到序列暂停标志");
            thread::yield_now();
        }
        (hook, t.elapsed().as_nanos() as u64)
    };
    let mut results = serde_json::Map::new();
    for (name, key) in [("single", F9), ("last_of_200", Z)] {
        if key == Z {
            state.note_key_down(a);
            state.note_key_down(b);
        }
        let mut hook = Vec::with_capacity(10_000);
        let mut output = Vec::with_capacity(10_000);
        let mut release = Vec::with_capacity(10_000);
        for i in 0..10_500 {
            let (h, o) = measure(key);
            let t = Instant::now();
            assert!(state.handle_key_event(WM_KEYUP, key));
            let rel = t.elapsed().as_nanos() as u64;
            if i >= 500 {
                hook.push(h);
                output.push(o);
                release.push(rel);
            }
        }
        if key == Z {
            state.note_key_up(a);
            state.note_key_up(b);
        }
        results.insert(name.into(),json!({"hook":summary(hook),"memory_output":summary(output),"release_hook":summary(release)}));
    }
    // 暂停时送上一次的真实松开语义，分散恢复相位；测的是恢复后的第一条消息，不计预等待。
    let mut resume = Vec::new();
    for i in 0..40 {
        state.set_paused(true);
        state.handle_key_event(WM_KEYUP, F9);
        thread::sleep(Duration::from_millis(5 + i * 17 % 40));
        state.set_paused(false);
        resume.push(measure(F9).1);
        state.handle_key_event(WM_KEYUP, F9);
    }
    state.exit();
    h.join().unwrap();
    results.insert("resume".into(), summary(resume));
    results.insert("build_201_ns".into(), json!(setup_ns));
    println!("INPUT_TIMINGS={}", serde_json::Value::Object(results));
}
