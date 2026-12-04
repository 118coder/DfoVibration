//! ★R2.20 按键映射高压回归 (200 组组合)。
//!
//! 目标: 模拟「启用 200 个按键映射组合」时, 钩子侧匹配与仲裁仍保持稳定,
//! 不出现随配置数线性恶化的延迟。全部纯内存, 不注入真实按键、不落盘。

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use smallvec::SmallVec;
use sorahk::config::{AppConfig, KeyMapping};
use sorahk::state::{AppState, EventDispatcher, InputDevice, InputEvent};
use sorahk::xinput::XInputHandler;

const WM_KEYDOWN: u32 = 0x0100;

const STRESS_COMBO_COUNT: usize = 200;

fn src_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

fn vk(name: &str) -> u32 {
    match AppState::input_name_to_device(name).expect("键名应可解析") {
        InputDevice::Keyboard(v) => v,
        other => panic!("{name} 不是键盘键: {other:?}"),
    }
}

fn combo_mapping(trigger: &str) -> KeyMapping {
    let mut m = KeyMapping::default();
    m.trigger_key = trigger.to_string();
    m.add_target_key("Q".to_string());
    m
}

/// 200 组三键组合, 全部以 Z 结尾 —— 最坏情况: 同一次 Z 按下要扫 200 个候选。
fn build_200_combos() -> AppConfig {
    let mut cfg = AppConfig::default();
    cfg.mappings.clear();
    let letters: Vec<char> = ('A'..='Y').collect();
    let mut count = 0;
    'outer: for i in 0..letters.len() {
        for j in (i + 1)..letters.len() {
            cfg.mappings
                .push(combo_mapping(&format!("{}+{}+Z", letters[i], letters[j])));
            count += 1;
            if count == STRESS_COMBO_COUNT {
                break 'outer;
            }
        }
    }
    assert_eq!(cfg.mappings.len(), STRESS_COMBO_COUNT);
    cfg
}

#[test]
fn stress_200_keyboard_combos_all_match_correctly() {
    let cfg = build_200_combos();
    let state = AppState::new(cfg.clone()).expect("200 组映射应能建表");
    let z = vk("Z");

    for m in &cfg.mappings {
        let expected = AppState::input_name_to_device(&m.trigger_key).unwrap();
        let parts: Vec<&str> = m.trigger_key.split('+').collect();
        for p in &parts {
            state.note_key_down(vk(p));
        }
        let matched = state.find_matching_combo(z);
        assert_eq!(matched, Some(expected), "组合 {} 应命中自身", m.trigger_key);
        for p in &parts {
            state.note_key_up(vk(p));
        }
    }
}

#[test]
fn stress_200_keyboard_combos_hook_match_stays_under_budget() {
    let state = AppState::new(build_200_combos()).expect("200 组映射应能建表");
    let (a, b, z) = (vk("A"), vk("B"), vk("Z"));
    const EVENTS: u32 = 20_000;

    // 预热一次, 避免首次 scc 读/页错误混入统计
    state.note_key_down(a);
    state.note_key_down(b);
    state.note_key_down(z);
    assert!(state.find_matching_combo(z).is_some());
    state.note_key_up(z);
    state.note_key_up(b);
    state.note_key_up(a);

    let started = Instant::now();
    for _ in 0..EVENTS {
        state.note_key_down(a);
        state.note_key_down(b);
        state.note_key_down(z);
        assert!(state.find_matching_combo(z).is_some());
        state.note_key_up(z);
        state.note_key_up(b);
        state.note_key_up(a);
    }
    let per_event_us = started.elapsed().as_micros() as f64 / EVENTS as f64;
    eprintln!("[stress] 200 组键盘组合匹配: {per_event_us:.1}µs/次 ({EVENTS} 次)");
    // 钩子总预算 1ms; 这里给 200µs 红线 (CI 压力+iter profile 仍有余量)。
    // 旧实现每次都建 HashSet 并遍历候选, 在慢机器上会逼近甚至超过该线。
    assert!(
        per_event_us < 200.0,
        "200 组映射下单次匹配 {per_event_us:.1}µs, 超过 200µs 红线"
    );
}

/// 记录派发顺序的测试替身: 必须「先松修饰键, 再按目标键」。
#[derive(Default)]
struct RecordingDispatcher(Arc<Mutex<Vec<String>>>);

impl EventDispatcher for RecordingDispatcher {
    fn dispatch(&self, event: InputEvent) {
        self.0.lock().unwrap().push(format!("{event:?}"));
    }

    fn dispatch_combo_press(&self, device: InputDevice, modifiers: SmallVec<[u32; 8]>) {
        let mut log = self.0.lock().unwrap();
        log.push(format!("release:{modifiers:?}"));
        log.push(format!("pressed:{device:?}"));
    }

    fn clear_cache(&self) {}
}

#[test]
fn stress_combo_modifier_release_is_offloaded_and_ordered() {
    let mut cfg = AppConfig::default();
    cfg.mappings.clear();
    cfg.mappings.push(combo_mapping("SHIFT+A"));

    let state = AppState::new(cfg).expect("单组映射应能建表");
    let log = Arc::new(Mutex::new(Vec::new()));
    state.set_worker_pool(Arc::new(RecordingDispatcher(log.clone())));

    state.handle_key_event(WM_KEYDOWN, vk("SHIFT"));
    state.handle_key_event(WM_KEYDOWN, vk("A"));

    let entries = log.lock().unwrap().clone();
    assert_eq!(entries.len(), 2, "应派发 1 次释放 + 1 次按下: {entries:?}");
    assert!(
        entries[0].starts_with("release:") && entries[0].contains(&vk("SHIFT").to_string()),
        "第一条应是修饰键释放: {entries:?}"
    );
    assert!(
        entries[1].starts_with("pressed:"),
        "第二条才是目标按下: {entries:?}"
    );
}

#[test]
fn stress_hook_hot_path_has_no_blocking_sendinput() {
    let events = fs::read_to_string(src_dir().join("state/events.rs")).unwrap();
    let hook = events
        .split("pub fn handle_key_event")
        .nth(1)
        .expect("handle_key_event 应存在")
        .split("/// 记录一次物理 keydown")
        .next()
        .unwrap();
    assert!(
        !hook.contains("SendInput("),
        "WH_KEYBOARD_LL 回调里不得直接 SendInput"
    );
    assert!(
        !hook.contains("thread::sleep"),
        "WH_KEYBOARD_LL 回调里不得 sleep"
    );
    assert!(
        hook.contains("dispatch_combo_press"),
        "组合键应走 worker 派发, 而非钩子内注入"
    );

    let turbo = fs::read_to_string(src_dir().join("state/turbo.rs")).unwrap();
    assert!(
        turbo.contains("pub(crate) fn release_modifiers_now"),
        "修饰键释放必须保留为 worker 可执行函数"
    );
}

#[test]
fn stress_200_xinput_combos_arbitrate_stably() {
    let mut matched = Vec::with_capacity(STRESS_COMBO_COUNT);
    for i in 0..STRESS_COMBO_COUNT as u32 {
        // id 全部 <32, 覆盖位图快路径; 三组互不相同
        matched.push(vec![0, 1 + i % 30, 20 + i / 30]);
    }
    let current = vec![0, 1, 20]; // 命中第 1 条 = 精确匹配

    let out = XInputHandler::arbitrate_matched_combos(&current, matched.clone());
    assert_eq!(
        out.iter().filter(|c| c.len() >= 2).count(),
        1,
        "任意一帧最多派发一条多键组合"
    );
    assert!(out.iter().any(|c| c == &vec![0, 1, 20]), "精确匹配应胜出");

    const ROUNDS: u32 = 2_000;
    let started = Instant::now();
    for _ in 0..ROUNDS {
        let out = XInputHandler::arbitrate_matched_combos(&current, matched.clone());
        assert_eq!(out.iter().filter(|c| c.len() >= 2).count(), 1);
    }
    let per_round_us = started.elapsed().as_micros() as f64 / ROUNDS as f64;
    eprintln!("[stress] 200 组 XInput 仲裁: {per_round_us:.1}µs/轮 ({ROUNDS} 轮)");
    assert!(
        per_round_us < 200.0,
        "200 组 XInput 仲裁 {per_round_us:.1}µs/轮, 超过 200µs 红线"
    );
}
