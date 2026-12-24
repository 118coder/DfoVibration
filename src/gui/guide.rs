//! Main window implementation and rendering logic.

use crate::gui::SorahkGui;
use crate::gui::theme::{self, Theme};
use crate::gui::types::Page;

use eframe::egui;

impl SorahkGui {
    /// 首次运行 · 第 1 弹: 询问是否 DFO 玩家 (决定震动入口显示; 答完进入使用说明)。
    pub(super) fn render_dfo_ask_window(&mut self, ctx: &egui::Context) {
        let th = self.theme();
        /* ★v19: 窗口 ID 必须唯一 —— 三个向导弹窗曾共用 ID " ", 同帧弹出的新窗口
         * 按钮与刚点击的按钮 ID 重合, 一次点击被吃两遍 (选完 DFO 直接跳过版本询问) */
        egui::Window::new("dfo_ask_window")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(480.0)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(th.card)
                    .stroke(egui::Stroke::new(1.0, th.stroke))
                    .corner_radius(egui::CornerRadius::same(theme::RADIUS_CARD))
                    .inner_margin(egui::Margin::same(24))
                    .show(ui, |ui| {
                        ui.set_min_width(420.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                egui::RichText::new("❓ 你是 DFO (地下城与勇士) 玩家吗?")
                                    .size(19.0)
                                    .strong()
                                    .family(Theme::font_bold())
                                    .color(th.title),
                            );
                            ui.add_space(theme::SP_M);
                        });
                        ui.label(th.hint_text(
                            "选「是」: 显示「通用震动」与「全职业预设」两个页面 —— 游戏内攻击/受击/评分\n等战斗事件会实时驱动手柄马达震动, 震动参数与职业预设均可在页内调校。",
                        ));
                        ui.add_space(theme::SP_XS);
                        ui.label(th.hint_text(
                            "选「不是」: 仅使用「音频震动」与「连发映射」—— 按任意游戏/影音的\n声音驱动手柄, 不显示 DFO 战斗事件震动的两个页面, 界面更清爽。",
                        ));
                        ui.add_space(theme::SP_M);
                        ui.vertical_centered(|ui| {
                            let yes =
                                ui.add_sized([300.0, 34.0], th.primary_button("🎮 是, 我是 DFO 玩家"));
                            ui.add_space(theme::SP_XS);
                            let no = ui.add_sized(
                                [300.0, 34.0],
                                th.secondary_button("🎧 不是, 仅使用音频震动与连发映射"),
                            );
                            if yes.clicked() || no.clicked() {
                                /* ★R2.14: dfo_player + 震动总开关联动写入走 backend
                                 * (set_dfo_player = config + 运行态镜像 + 落盘) */
                                let dfo = yes.clicked();
                                let _ = self.backend.set_dfo_player(dfo);
                                self.dfo_ask_answered = true;
                                /* 非 DFO 玩家 → 隐藏「通用震动/全职业预设」两个战斗事件页;
                                 * 音频震动与连发映射保留可用 */
                                if !dfo
                                    && matches!(
                                        self.active_page,
                                        Page::Vibration | Page::JobPresets | Page::DfoSmart
                                    )
                                {
                                    self.active_page = Page::Gamepad;
                                }
                                /* ★R2.22 DFO 玩家 → 第 1.2 弹先问「是否会做专业参数调整」:
                                 *   是 → 维持现有流程 (第 1.5 弹客户端版本 → 使用说明);
                                 *   否 → 自动进 DFO智能震动 (跳过版本询问直接使用说明);
                                 * 非 DFO 玩家 → 直接进第 2 弹使用说明 (音频震动与连发可用) */
                                if dfo {
                                    self.show_pro_ask = true;
                                    self.modal_defer = 1; /* 防同帧点击穿透 */
                                } else {
                                    self.show_guide = true;
                                    self.modal_defer = 1;
                                }
                            }
                            ui.add_space(theme::SP_XS);
                            ui.label(th.hint_text("该选择随时可在「设置 → DFO 震动功能」中更改"));
                        });
                    });
            });
    }


    /// ★R2.22 首次运行 · 第 1.2 弹 (仅 DFO 玩家): 「您会进行专业的手柄参数调整吗?」
    ///
    /// - 选「是」: 维持现有流程（第 1.5 弹客户端版本 → 使用说明），显示「通用震动 / 全职业预设」；
    /// - 选「否」: 进入 DFO智能震动 —— 隐藏上述两个专业页签，自动切 S1 ACT 老版本路线 +
    ///   应用「ACT1 特供」预设 + 开启混合震动(30%) + 音频震动，跳过客户端版本询问。
    pub(super) fn render_pro_ask_window(&mut self, ctx: &egui::Context) {
        let th = self.theme();
        egui::Window::new("pro_ask_window")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(500.0)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(th.card)
                    .stroke(egui::Stroke::new(1.0, th.stroke))
                    .corner_radius(egui::CornerRadius::same(theme::RADIUS_CARD))
                    .inner_margin(egui::Margin::same(24))
                    .show(ui, |ui| {
                        ui.set_min_width(440.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                egui::RichText::new("🛠️ 您会进行专业的手柄参数调整吗?")
                                    .size(19.0)
                                    .strong()
                                    .family(Theme::font_bold())
                                    .color(th.title),
                            );
                            ui.add_space(theme::SP_M);
                        });
                        ui.label(
                            egui::RichText::new("🛠️ 选「是」· 专业参数模式")
                                .size(13.0)
                                .strong()
                                .color(th.title),
                        );
                        ui.label(th.hint_text(
                            "显示「通用震动」「全职业预设」，能按职业、逐项细调。\n适合：会调参数、想自己定手感的玩家。",
                        ));
                        ui.add_space(theme::SP_XS);
                        ui.label(
                            egui::RichText::new("✨ 选「否」· DFO智能震动")
                                .size(13.0)
                                .strong()
                                .color(th.title),
                        );
                        ui.label(th.hint_text(
                            "自动配好整套震动方案，震感跟着攻击有轻有重：\n· 鬼剑士巨剑命中：由重到轻\n· 血法师高速连击：粒粒分明（小蝙蝠轻震、猎犬重震）\n· 征战者重武器：一刀一顿、轻重分明\n· 怪物：BOSS 潜入地面会震；光之城主闪电随距离远近反馈不同\n自动套用 ACT1 特供 + 混合震动 30% + 音频震动，只留三个常用调节。\n适合：不想折腾、开箱即用的玩家。",
                        ));
                        ui.add_space(theme::SP_M);
                        ui.vertical_centered(|ui| {
                            let yes = ui.add_sized(
                                [280.0, 34.0],
                                th.primary_button("🛠️ 选「是」"),
                            );
                            ui.add_space(theme::SP_XS);
                            let no = ui.add_sized(
                                [280.0, 34.0],
                                th.secondary_button("✨ 选「否」· 用 DFO智能震动"),
                            );
                            if yes.clicked() || no.clicked() {
                                if yes.clicked() {
                                    /* 专业参数模式: 维持现有流程 (版本询问 → 使用说明) */
                                    let _ = self.backend.update_config(
                                        crate::ui_api::Commit::Save,
                                        |c| c.dfo_smart_mode = false,
                                    );
                                    self.show_pro_ask = false;
                                    self.show_edition_ask = true;
                                    self.modal_defer = 1;
                                } else {
                                    self.enter_dfo_smart_mode();
                                }
                            }
                            ui.add_space(theme::SP_XS);
                            ui.label(th.hint_text(
                                "选完会记住；以后想换，点标题栏「?」重新走一遍向导就行",
                            ));
                        });
                    });
            });
    }

    /// ★R2.22 选「否」: 打开 DFO智能震动 —— 持久化智能模式并写入默认联动参数。
    fn enter_dfo_smart_mode(&mut self) {
        /* ① 自动切 S1 ACT 老版本路线 + 应用「ACT1 特供」(默认方案固定) */
        let from = self.backend.with_config(|c| c.vib_legacy_client);
        self.switch_vibration_edition(from, true);
        let _ = self.backend.apply_vibration_preset_by_name("ACT1 特供");
        /* ② 自动联动: 音频震动 + 混合震动开启, 混合震动参数 (DLL 权重) 默认 30%
         *    + 持久化智能模式标记 (跳过客户端版本询问), 走 backend 单一写路径 */
        let _ = self.backend.apply_dfo_smart_defaults();
        self.show_pro_ask = false;
        self.show_edition_ask = false;
        self.show_guide = true;
        self.modal_defer = 1;
    }

    /// 首次运行 · 第 1.5 弹 (仅 DFO 玩家): 询问客户端版本, 决定震动引擎路线。
    /// S1 ACT → 老方案 (配老版 DLL 的事件语义); S4+ 新版 → 现行新方案。设置里可随时切换。
    pub(super) fn render_edition_ask_window(&mut self, ctx: &egui::Context) {
        let th = self.theme();
        egui::Window::new("edition_ask_window")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(480.0)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(th.card)
                    .stroke(egui::Stroke::new(1.0, th.stroke))
                    .corner_radius(egui::CornerRadius::same(theme::RADIUS_CARD))
                    .inner_margin(egui::Margin::same(24))
                    .show(ui, |ui| {
                        ui.set_min_width(420.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                egui::RichText::new("🕹️ 你玩的是哪个版本的 DFO?")
                                    .size(19.0)
                                    .strong()
                                    .family(Theme::font_bold())
                                    .color(th.title),
                            );
                            ui.add_space(theme::SP_M);
                        });
                        ui.label(th.hint_text(
                            "选「S1 ACT 老版本」: 使用老版专用采集 DLL 的震动方案 (通道保持震/\n跳字脉冲/量纲归一), 配合老客户端的事件节奏校调。",
                        ));
                        ui.add_space(theme::SP_XS);
                        ui.label(th.hint_text(
                            "选「S4 之后的新版本」: 使用现行震动方案 —— 清脆、无持续干扰,\n为本版本客户端的事件流校调 (推荐/默认)。",
                        ));
                        /* ★v24.20 用户指定新增: 两个都能用, 只是算法口味不同 */
                        ui.add_space(theme::SP_XS);
                        ui.label(th.hint_text("选哪个版本都可以，算法不同，都是通用的。"));
                        ui.add_space(theme::SP_M);
                        ui.vertical_centered(|ui| {
                            let s1 = ui.add_sized(
                                [260.0, 34.0],
                                th.primary_button("🕹️ S1 ACT 老版本 (2008 客户端 · 推荐)"),
                            );
                            ui.add_space(theme::SP_XS);
                            let s4 = ui.add_sized(
                                [260.0, 34.0],
                                th.secondary_button("🆕 S4 之后的新版本"),
                            );
                            if s1.clicked() || s4.clicked() {
                                let from = self
                                    .backend
                                    .with_config(|c| c.vib_legacy_client);
                                let to = s1.clicked();
                                /* ★v24.13: 换客户端路线 = 换**整套**震动参数 (S1/S4 各一套, 互不污染);
                                 * 目标路线首次使用则套该路线内置默认预设。
                                 * ★R2.14: 路线切换本体走 backend (switch_vibration_edition 内部已改造),
                                 * asked 标记随既有保存链路落盘。 */
                                self.switch_vibration_edition(from, to);
                                let _ = self.backend.update_config(
                                    crate::ui_api::Commit::Save,
                                    |c| c.vib_edition_asked = true,
                                );
                                self.show_edition_ask = false;
                                /* 选完进入第 2 弹: 使用说明 (延迟一帧防点击穿透) */
                                self.show_guide = true;
                                self.modal_defer = 1;
                            }
                            ui.add_space(theme::SP_XS);
                            ui.label(th.hint_text("该选择随时可在「设置 → DFO 震动功能」中切换"));
                        });
                    });
            });
    }

    /// 首次运行 · 第 2 弹 / 标题栏「?」: 使用说明 (快速上手 + 基础功能)。
    pub(super) fn render_guide_window(&mut self, ctx: &egui::Context) {
        let th = self.theme();
        egui::Window::new("guide_window")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(600.0)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(th.card)
                    .stroke(egui::Stroke::new(1.0, th.stroke))
                    .corner_radius(egui::CornerRadius::same(theme::RADIUS_CARD))
                    .inner_margin(egui::Margin::same(24))
                    .show(ui, |ui| {
                        ui.set_min_width(520.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                egui::RichText::new("🎮 欢迎使用 DfoVibration-V3")
                                    .size(22.0)
                                    .strong()
                                    .family(Theme::font_bold())
                                    .color(th.title),
                            );
                            ui.add_space(theme::SP_XS);
                            ui.label(th.hint_text("快速上手 · 所有修改实时生效, 无需手动保存 · 标题栏「?」可随时重跑本向导 (重选 DFO / 版本)"));
                            ui.add_space(theme::SP_M);
                        });
                        let steps: Vec<(&str, &str)> = vec![
                            ("① 连发映射 — 核心功能", "「+ 新增映射」把键盘/鼠标/手柄按键连发成任意目标键; 切换热键 DELETE 一键启停"),
                            ("② 手柄映射 — 即点即用", "直接点手柄图上的按键绑定目标键, 修改立即生效; 已配置按键列在下方, 点击可快速跳转编辑"),
                            ("③ 音频震动 — 任何游戏都能用", "「音频震动」页按游戏/影音的声音驱动手柄, 不依赖 DFO 事件; 默认关闭, 需要时到页内打开"),
                            ("④ 极简模式 — 小窗挂机", "顶栏「简」一键切到只保留连发/震动开关的小窗, 「完整界面」随时返回"),
                            ("⑤ 托盘常驻 — 关窗不退出", "点 × 最小化到托盘继续运行; 托盘图标右键可暂停/打开/退出"),
                        ];
                        for (t, d) in &steps {
                            ui.label(
                                egui::RichText::new(*t)
                                    .size(14.0)
                                    .strong()
                                    .family(Theme::font_bold())
                                    .color(th.accent_text),
                            );
                            ui.label(th.hint_text(*d));
                            ui.add_space(theme::SP_XS);
                        }
                        ui.add_space(theme::SP_M);
                        ui.vertical_centered(|ui| {
                            ui.label(th.hint_text(
                                "第三方手柄连不上? 先到「设置旁的手柄图标」里点「重置手柄」重新握手;\n非 XInput 手柄在手柄映射页点任意按键即可走 Raw Input 激活流程。",
                            ));
                            ui.add_space(theme::SP_XS);
                            if ui.add_sized([180.0, 34.0], th.primary_button("开始使用")).clicked() {
                                /* ★R2.14: guide_seen 落盘走 backend */
                                let _ = self.backend.update_config(
                                    crate::ui_api::Commit::Save,
                                    |c| c.guide_seen = true,
                                );
                                self.first_run_rerun = false;
                                self.show_guide = false;
                            }
                            ui.add_space(theme::SP_XS);
                            ui.label(th.hint_text("随时可在「设置 → DFO 震动功能」更改 DFO 选择"));
                        });
                    });
            });
    }

}
