//! 只向 egui 离屏上下文发送事件，不移动系统鼠标、不开声卡、不启动设备线程。
use super::*;
use crate::gui::{
    lite::{LitePage, LiteState},
    types::Page,
};

fn find_label(shape: &egui::Shape, label: &str) -> Option<egui::Pos2> {
    match shape {
        egui::Shape::Vec(v) => v.iter().find_map(|s| find_label(s, label)),
        egui::Shape::Text(t) if t.galley.text() == label => {
            Some(t.pos + t.galley.size() * 0.5)
        }
        _ => None,
    }
}

fn frame(app: &mut HeadlessGui, lite: &mut Option<LiteState>) -> egui::FullOutput {
    match lite {
        Some(st) => app.render_lite_once(st),
        None => app.render_once(),
    }
}

fn click(app: &mut HeadlessGui, lite: &mut Option<LiteState>, pos: egui::Pos2) {
    app.headless
        .pending_events
        .push(egui::Event::PointerMoved(pos));
    frame(app, lite);
    for pressed in [true, false] {
        app.headless
            .pending_events
            .push(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        frame(app, lite);
    }
}

#[test]
fn full_and_lite_offer_one_working_opt_in_per_enhanced_mode() {
    let out_dir = std::env::var_os("SORAHK_AUDIO_SHOTS").map(std::path::PathBuf::from);
    for is_lite in [false, true] {
        let mut cfg = AppConfig::default();
        cfg.language = crate::i18n::Language::SimplifiedChinese;
        cfg.dark_mode = !is_lite;
        cfg.classic_mode = false;
        cfg.minimal_mode = false;
        cfg.audio_haptics.enabled = true;
        let mut opts = HeadlessOptions::default();
        if is_lite {
            opts.width = 940.0;
        }
        if let Some(path) = &out_dir {
            opts.out_dir = path.clone();
        }
        let mut app = HeadlessGui::new(cfg, opts).unwrap();
        let backend = app.gui.backend.clone();
        assert!(backend.cfg.path().is_none());
        *backend.app.pad_labels.write().unwrap() = "飞智 Flydigi、机械师 Machenike G5 Pro".into();
        assert!(!backend.with_config(|c| c.update.auto_check));
        app.gui.skip_first_run_for_shot();
        app.gui.set_prewarmed_textures(None, None, !is_lite);
        app.gui.set_page(Page::AudioHaptics);
        let mut lite = is_lite.then(|| {
            let mut st = LiteState::default();
            st.page = LitePage::Audio;
            st
        });
        let enabled = |mode| backend.with_config(|c| c.audio_haptics.separation_test.enabled(mode));
        for mode in [0, 1, 2, 3, 0, 1, 2] {
            backend.set_audio_algorithm_mode(mode);
            for _ in 0..3 {
                frame(&mut app, &mut lite);
            }
            let out = frame(&mut app, &mut lite);
            let positions = |label: &str| {
                out.shapes
                    .iter()
                    .filter_map(|s| find_label(&s.shape, label))
                    .collect::<Vec<_>>()
            };
            assert_eq!(positions("检测到的手柄接口：飞智 Flydigi、机械师 Machenike G5 Pro").len(), 1);
            assert_eq!(positions("原生手柄震动").len(), 1);
            assert!(positions("蓝牙震动（PS5 / NS Pro / Steam）").is_empty());
            let buttons = positions("新算法测试");
            let hints = positions(
                "切换窗口的时候产生震动是正常的，是智能算法正在提取样本进行重新识别",
            );
            assert_eq!(
                hints.len(),
                usize::from(matches!(mode, 1 | 2)),
                "切窗提示: mode {mode}, lite={is_lite}"
            );
            assert_eq!(
                buttons.len(),
                usize::from(mode != 0),
                "mode {mode}, lite={is_lite}"
            );
            if mode == 0 {
                continue;
            }
            let was_on = enabled(mode);
            let pos = buttons[0];
            if let Some(hint) = hints.first() {
                assert!(hint.y < pos.y, "切窗提示应在新算法开关上方");
            }
            assert!(
                pos.y < app.headless.options().height,
                "首屏看不到开关: {pos:?}"
            );
            click(&mut app, &mut lite, pos);
            assert_eq!(
                enabled(mode),
                !was_on,
                "mode {mode}, lite={is_lite}, at {pos:?}"
            );
            if out_dir.is_some() && !was_on {
                frame(&mut app, &mut lite);
                let out = frame(&mut app, &mut lite);
                let label = if is_lite { "Lite" } else { "Full" };
                let name = ["A", "B", "C", "D"][mode as usize];
                app.headless.shot(&out, &format!("{label}-{name}")).unwrap();
            }
        }
        assert!(!enabled(0) && !enabled(1) && !enabled(2) && enabled(3));
        backend.flush_all();
        assert!(!backend.cfg.any_dirty());
    }
}
