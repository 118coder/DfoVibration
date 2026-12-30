//! 只向 egui 离屏上下文发送事件，不移动系统鼠标、不开声卡、不启动设备线程。
use super::*;
use crate::gui::{
    lite::{Density, LitePage, LiteState},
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

fn label_pos(out: &egui::FullOutput, text: &str) -> Option<egui::Pos2> {
    out.shapes.iter().find_map(|s| find_label(&s.shape, text))
}

fn click_text(app: &mut HeadlessGui, lite: &mut Option<LiteState>, text: &str) {
    for _ in 0..3 {
        frame(app, lite);
    }
    let out = frame(app, lite);
    let pos = label_pos(&out, text).unwrap_or_else(|| panic!("找不到按钮 {text}"));
    let opts = app.headless.options();
    assert!(pos.x < opts.width && pos.y < opts.height, "按钮超出画面 {text} {pos:?}");
    click(app, lite, pos);
}

#[test]
fn cinema_selector_and_presets_work_across_full_lite_and_minimal() {
    use crate::state::audio_state::{AUDIO_ALGO_B, AUDIO_ALGO_E};

    for (is_lite, minimal, width, height) in [
        (false, false, 1060.0, 1650.0),
        (true, false, 740.0, 1650.0),
        (false, true, 430.0, 700.0),
    ] {
        let mut cfg = AppConfig::default();
        cfg.language = crate::i18n::Language::SimplifiedChinese;
        cfg.dark_mode = !is_lite;
        cfg.classic_mode = false;
        cfg.minimal_mode = minimal;
        cfg.dfo_player = !minimal;
        cfg.audio_haptics.enabled = true;
        cfg.audio_haptics.hybrid_enabled = true;
        cfg.audio_haptics.whitelist_enabled = true;
        cfg.audio_haptics.audio_algorithm_mode = Some("b".into());
        let opts = HeadlessOptions { width, height, ..Default::default() };
        let mut app = HeadlessGui::new(cfg, opts).unwrap();
        let backend = app.gui.backend.clone();
        assert!(backend.cfg.path().is_none());
        app.gui.skip_first_run_for_shot();
        app.gui.set_prewarmed_textures(None, None, !is_lite);
        app.gui.set_page(Page::AudioHaptics);
        let mut lite = is_lite.then(|| {
            let mut st = LiteState::default();
            st.page = LitePage::Audio;
            st.density = Density::All;
            st
        });
        click_text(&mut app, &mut lite, "E 影音");
        let audio = backend.audio_frame();
        assert_eq!(audio.resolved_mode(), AUDIO_ALGO_E);
        assert_eq!(audio.preset, "影院标准");
        assert!(audio.hybrid_enabled && audio.whitelist_enabled);
        if !minimal {
            for _ in 0..3 {
                frame(&mut app, &mut lite);
            }
            let out = frame(&mut app, &mut lite);
            for label in [
                "影院标准", "夜间轻柔", "动作增强", "左侧震动", "右侧震动",
                "低频轨道", "中频轨道", "高频轨道",
            ] {
                assert!(label_pos(&out, label).is_some(), "缺少 {label}, lite={is_lite}");
            }
            for label in ["新算法测试", "启用混合震动", "屏蔽校准 (3 秒)", "屏蔽选项", "打击对比度"] {
                assert!(label_pos(&out, label).is_none(), "多余选项 {label}, lite={is_lite}");
            }
            if is_lite {
                for label in [
                    "全局总强度", "左侧强度", "右侧强度",
                    "低频轨道", "中频轨道", "高频轨道",
                ] {
                    assert!(label_pos(&out, label).is_some(), "缺少 {label}");
                }
            }
            click_text(&mut app, &mut lite, "夜间轻柔");
            assert_eq!(backend.audio_frame().preset, "夜间轻柔");
        }
        click_text(&mut app, &mut lite, "B 智能");
        assert_eq!(backend.audio_frame().resolved_mode(), AUDIO_ALGO_B);
        click_text(&mut app, &mut lite, "E 影音");
        let restored = backend.audio_frame();
        assert_eq!(restored.resolved_mode(), AUDIO_ALGO_E);
        assert_eq!(restored.preset, if minimal { "影院标准" } else { "夜间轻柔" });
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
