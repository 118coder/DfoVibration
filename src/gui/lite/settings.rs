//! Lite 设置页 —— 只保留简版真正需要的四块：
//! 外观与语言 / 设备管理 / 检查更新 / 关于。
//!
//! ## 为什么不是把完整版设置弹窗搬过来
//! 完整版那个弹窗是"配置编辑器"（连发映射、触发键录制、白名单、注入、职业预设…），
//! 简版没有连发与映射，搬过来只会带进一堆点了没用的开关。
//! 这里按简版的真实需求重排，但**每一块都复用完整版同一份实现**：
//! - 设备管理 → `SorahkGui::render_device_manager_dialog`（完整版同款弹窗：
//!   XInput/HID 列表、马达测试、设备 API 偏好、重新激活）
//! - 检查更新 → `SorahkGui::settings_section_update`（完整版同一张卡）
//! - 关于 → `gui::about_dialog::render_about_dialog`（完整版同一个弹窗）

use eframe::egui;

use crate::gui::SorahkGui;
use crate::gui::theme::{SP_M, SP_S, SP_XS, Theme};
use crate::gui::widgets;
use crate::update::APP_VERSION;

use super::{LiteState, footer_status};

impl SorahkGui {
    pub(super) fn lite_settings_page(
        &mut self,
        ui: &mut egui::Ui,
        th: &Theme,
        st: &mut LiteState,
        audio: &crate::config::AudioHapticsConfig,
        tele: Option<&crate::state::audio_state::AudioTelemetry>,
        status: u8,
    ) {
        /* ── 运行状态 (与顶栏同一份判定, 放在这里方便排查) ── */
        let (color, text) = footer_status(th, audio.enabled, status, tele);
        th.card(ui, Some("运行状态"), |ui| {
            ui.horizontal(|ui| {
                widgets::status_dot(ui, color, false, 4.0);
                ui.add_space(SP_XS);
                ui.label(egui::RichText::new(text).size(13.0).strong().color(th.heading));
            });
            ui.add_space(SP_XS);
            ui.label(th.hint_text(
                "音频震动只读取系统正在播放的声音；关掉总开关或退出程序都会立即停止。",
            ));
        });

        ui.add_space(SP_M);

        self.settings_section_startup(ui);

        /* ── 外观与语言 ── */
        self.lite_appearance_card(ui, th);

        ui.add_space(SP_M);

        /* ── 设备管理 ── */
        th.card_with_actions(
            ui,
            Some("设备管理"),
            |ui| {
                th.badge(ui, "手柄 / 键盘", th.text_weak, th.faint);
            },
            |ui| {
                ui.label(th.hint_text(
                    "查看已连接的手柄与 HID 设备、单独测试左右马达、按设备选择 API（XInput / Raw Input）。\
                     换手柄、马达不震、识别不到设备时来这里。",
                ));
                ui.add_space(SP_S);
                if ui.add(th.primary_button("打开设备管理")).clicked() {
                    st.show_device_manager = true;
                }
            },
        );

        ui.add_space(SP_M);

        /* ── 检查更新 (完整版同一张卡) ── */
        self.settings_section_update(ui);

        ui.add_space(SP_M);

        /* ── 关于 ── */
        th.card_with_actions(
            ui,
            Some("关于"),
            |ui| {
                th.badge(ui, APP_VERSION, th.accent_text, th.accent_soft);
            },
            |ui| {
                ui.label(th.hint_text(
                    "DfoVibration Lite —— 音频震动简版。只做一件事：把游戏声音变成手柄震动。",
                ));
                ui.add_space(SP_XS);
                ui.label(th.hint_text(
                    "与完整版共用同一份 DfoVibration.pack（白名单 / 预设 / 手感参数互通），\
                     但两个版本不要同时运行。",
                ));
                ui.add_space(SP_S);
                ui.horizontal(|ui| {
                    if ui.add(th.secondary_button("关于本软件")).clicked() {
                        st.show_about = true;
                    }
                });
            },
        );

        ui.add_space(SP_M);
        ui.label(th.hint_text(
            "提示：关闭窗口不会退出程序（默认最小化到托盘）；要完全退出请用托盘菜单的「退出」。",
        ));
    }

    /// 外观与语言卡：深色/浅色 + 界面语言（都是即时生效 + 落盘）。
    fn lite_appearance_card(&mut self, ui: &mut egui::Ui, th: &Theme) {
        let (dark, language) = self.backend.with_config(|c| (c.dark_mode, c.language));
        let mut set_dark: Option<bool> = None;
        let mut set_lang: Option<crate::i18n::Language> = None;

        th.card(ui, Some("外观与语言"), |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("主题").size(13.0).color(th.text));
                ui.add_space(SP_S);
                if ui
                    .selectable_label(dark, egui::RichText::new("深色").size(13.0).strong())
                    .clicked()
                    && !dark
                {
                    set_dark = Some(true);
                }
                ui.add_space(SP_XS);
                if ui
                    .selectable_label(!dark, egui::RichText::new("浅色").size(13.0).strong())
                    .clicked()
                    && dark
                {
                    set_dark = Some(false);
                }
            });

            ui.add_space(SP_S);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("语言").size(13.0).color(th.text));
                ui.add_space(SP_S);
                egui::ComboBox::from_id_salt("lite_language_selector")
                    .selected_text(language.display_name())
                    .width(150.0)
                    .show_ui(ui, |ui| {
                        for &lang in crate::i18n::Language::all() {
                            if ui
                                .selectable_label(lang == language, lang.display_name())
                                .clicked()
                            {
                                set_lang = Some(lang);
                            }
                        }
                    });
            });
            ui.add_space(SP_XS);
            ui.label(th.hint_text("改完立即生效，不用重启。"));
        });

        if let Some(v) = set_dark {
            self.dark_mode = v;
            let _ = self
                .backend
                .update_config(crate::ui_api::Commit::Save, |c| c.dark_mode = v);
        }
        if let Some(lang) = set_lang {
            let _ = self
                .backend
                .update_config(crate::ui_api::Commit::Reload, |c| c.language = lang);
            self.update_translations(lang);
            crate::gui::fonts::load_fonts(ui.ctx(), lang);
        }
    }
}
