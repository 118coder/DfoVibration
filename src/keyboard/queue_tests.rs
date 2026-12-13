//! 只操作内存控制键或截获队列；带真实键名的组合绝不送到 worker。
use super::*;
use crate::config::{AppConfig, KeyMapping};
use crate::state::EventDispatcher;
use smallvec::smallvec;

fn mapping(trigger: &str, output: &str) -> KeyMapping {
    KeyMapping {
        trigger_key: trigger.into(),
        target_keys: smallvec![output.into()],
        turbo_enabled: false,
        ..Default::default()
    }
}

#[test]
fn queue_boundaries_and_accounting() {
    let start = EVENT_BACKLOG.load(Ordering::Relaxed);
    let mut cfg = AppConfig::default();
    cfg.mappings = vec![
        mapping("F9", "KeySequencePause"),
        mapping("SHIFT+Z", "MOUSE_UP"),
    ];
    let state = Arc::new(AppState::new(cfg.clone()).unwrap());
    let (tx, rx) = channel();
    let (mouse, mrx) = channel();
    let mut pool = WorkerPool::new(8, state.clone(), mouse);
    pool.add_worker(tx.clone()); // 模拟只有一条线程创建成功
    assert_eq!(pool.worker_count, 1);
    let device = AppState::input_name_to_device("SHIFT+Z").unwrap();
    pool.dispatch_combo_press(device.clone(), smallvec![0x10]);
    pool.dispatch(InputEvent::Released(device.clone()));
    assert_eq!(
        mrx.try_recv().unwrap().take().1,
        InputEvent::ReleaseModifiers(smallvec![0x10])
    );
    assert_eq!(
        mrx.try_recv().unwrap().take().1,
        InputEvent::Pressed(device.clone())
    );
    assert_eq!(
        mrx.try_recv().unwrap().take().1,
        InputEvent::Released(device)
    );
    assert!(rx.try_recv().is_err());
    let d = InputDevice::Keyboard(0x78);
    assert!(matches!(
        state.get_input_mapping(&d).unwrap().sequence_ctl,
        Some(crate::state::SequenceCtl::Pause)
    ));
    let press = || InputEvent::Pressed(d.clone());
    let epoch = state.input_epoch();
    pool.dispatch(press());
    state.set_paused(true);
    pool.dispatch(press());
    let paused = state.input_epoch();
    state.set_paused(true);
    assert_eq!(paused, state.input_epoch());
    state.set_paused(false);
    assert_ne!(epoch, state.input_epoch());
    pool.dispatch(press());
    let previous = state.input_epoch();
    state.reload_config(cfg).unwrap();
    assert_ne!(previous, state.input_epoch());
    assert!(!state.is_paused());
    drop(pool);
    drop(tx);
    KeyboardHook::turbo_worker(0, state.clone(), rx); // 断开发送端后必须结束，不能忙旋
    assert!(
        !state.sequence_paused.load(Ordering::Relaxed),
        "不能重放暂停/换表以前的消息"
    );

    let (tx, rx) = channel();
    let epoch = state.input_epoch();
    WorkItem::post(&tx, epoch, press());
    WorkItem::post(&tx, epoch, InputEvent::Released(d.clone()));
    WorkItem::post(&tx, epoch + 2, press());
    let mut staged = None;
    let dropped = KeyboardHook::drain_and_coalesce(
        &state,
        &mut HashMap::new(),
        &rx,
        epoch,
        press(),
        rx.try_recv().unwrap(),
        &mut staged,
    );
    assert_eq!(dropped, 2);
    assert!(
        !state.sequence_paused.load(Ordering::Relaxed),
        "最后松开要压过积压的按下"
    );
    assert_eq!(staged.take().unwrap().take(), (epoch + 2, press()));
    WorkItem::post(&tx, epoch, press());
    drop(rx); // 未取出的一条
    WorkItem::post(&tx, epoch, press()); // 接收线程已退出
    assert_eq!(start, EVENT_BACKLOG.load(Ordering::Relaxed));

    let (tx, rx) = channel();
    WorkItem::post(&tx, epoch, press());
    drop(tx);
    KeyboardHook::turbo_worker(0, state.clone(), rx);
    assert!(
        state.sequence_paused.load(Ordering::Relaxed),
        "有效的新按下必须到达"
    );
    assert_eq!(start, EVENT_BACKLOG.load(Ordering::Relaxed));
}

#[test]
fn unlocking_a_held_key_does_not_relock_on_repeat() {
    let mut rt = DevRuntime {
        last_time: Instant::now(),
        interval: 10,
        duration: 1,
        action: crate::state::OutputAction::SequenceControl(crate::state::SequenceCtl::Pause),
        turbo: false,
        run_gap: 0,
        run_recheck: false,
        revision: 0,
        lock_enabled: true,
        locked: true,
        phys_held: true,
        release_action: None,
        is_sequence: false,
    };
    assert_eq!(rt.lock_press(), None);
    rt.phys_held = false; // 第一次物理松开
    assert_eq!(rt.lock_press(), Some(false));
    for _ in 0..100 {
        assert_eq!(rt.lock_press(), None);
        assert!(!rt.locked && rt.phys_held);
    }
    let device = InputDevice::Keyboard(0x78);
    let mut devices = HashMap::from([(device.clone(), rt)]);
    let state = Arc::new(AppState::new(AppConfig::default()).unwrap());
    KeyboardHook::handle_input_event(&state, &mut devices, InputEvent::Released(device));
    assert!(devices.is_empty());
}
