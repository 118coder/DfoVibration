//! Lite 音频震动页 —— 与主版**同一套卡片**，只按「详细程度」分级显示。
//!
//! ## 设计原则（R2.18 修正版）
//! - **功能不削减**：音频模式、模式参数、手感调节、屏蔽、高级、预设管理、
//!   备份分享 —— 主版音频页有的，简版一个不少。
//! - **门槛降低**：页面顶部一个三档开关「简单 / 进阶 / 全部」，默认**简单**。
//!   简单只显示"开 → 选场景 → 看效果"这条主链路；想调的人自己往下切一档，
//!   而不是一进来就被 11 张卡片糊脸。
//! - **风格完全一致**：所有卡片直接调用主版 `audio_*_card` / `audio_hero`
//!   （`pub(super)` 复用），配色、间距、控件、文案风格与主版同源，
//!   不存在"简版另有一套视觉"。改主版卡片 = 简版同步生效。
//!
//! ## 与主版唯一的结构差异
//! 主版音频页有一张「听哪些声音（白名单）」卡片，含"名单来源：连发那份/单独一份"。
//! 简版没有连发，这个概念无意义，所以换成**一行生效范围 + 「管理名单」跳转**，
//! 完整名单管理放在「白名单」页签（见 `whitelist.rs`）。

use eframe::egui;

use crate::config::AudioHapticsConfig;
use crate::gui::SorahkGui;
use crate::gui::theme::{SP_L, SP_M, SP_S, SP_XS, Theme};
use crate::gui::widgets;
use crate::state::audio_state::{AUDIO_ALGO_E, AudioTelemetry};

use super::{Density, LitePage, LiteState, effective_whitelist_count, file_name};

impl SorahkGui {
    pub(super) fn lite_audio_page(
        &mut self,
        ui: &mut egui::Ui,
        th: &Theme,
        audio: &AudioHapticsConfig,
        tele: &Option<AudioTelemetry>,
        status: u8,
        st: &mut LiteState,
    ) {
        let enabled = audio.enabled;
        let mode = audio.resolved_mode();
        let cinema = mode == AUDIO_ALGO_E;
        let calib = self.backend.audio_calibration_result();

        // ── 门槛开关（本页唯一的新概念）──
        density_bar(ui, th, st, cinema);
        ui.add_space(SP_M);

        // ① 总开关 + 状态 + 自检/校准（主版原卡）
        self.audio_hero(ui, th, tele, status, audio);

        // ①.5 生效范围（一行结论 + 跳转；完整管理在「白名单」页签）
        self.scope_row(ui, th, audio, tele, st);

        // ② 音频模式（完整保留）
        if self.audio_smart_card(ui, th, audio, tele, enabled && status == crate::state::audio_state::AUDIO_STATUS_RUNNING) {
            ui.ctx().request_repaint();
            return; // 下一帧使用恢复后的模式参数，不让旧快照继续参与交互。
        }

        // 校准建议条（引擎给出更合适的门槛时才出现）
        self.audio_calib_strip(ui, th, calib, mode);

        // ③ 场景预设
        self.audio_presets_card(ui, th, audio);

        // ④ 实时监测
        self.audio_monitor_card(ui, th, tele, enabled, audio);

        // ── 进阶：模式专属参数 + 手感调节 ──
        if st.density >= Density::Pro {
            ui.add_space(SP_L);
            section_head(ui, th, if cinema { "进阶 · 震动力度" } else { "进阶 · 模式参数与手感" });
            self.audio_mode_params_card(ui, th, audio, tele);
            self.audio_tuning_card(ui, th, audio);
        }

        // ── 全部：预设管理 + 备份 + 屏蔽 + 高级 ──
        if st.density == Density::All {
            ui.add_space(SP_L);
            section_head(ui, th, if cinema { "全部 · 预设管理与备份" } else { "全部 · 预设管理 / 屏蔽 / 高级" });
            widgets::split_cols(ui, 2, SP_L, |ui, i| {
                if i == 0 {
                    self.audio_user_presets_card(ui, th, audio);
                } else {
                    self.audio_backup_card(ui, th, audio);
                }
            });
            ui.add_space(SP_M);
            self.audio_mask_card(ui, th, audio);
            self.audio_advanced_card(ui, th, audio);
        }

        ui.add_space(SP_M);
        if st.density != Density::All {
            ui.horizontal(|ui| {
                ui.label(th.hint_text(match st.density {
                    Density::Simple if cinema => "还可以分别调节左右震动力度",
                    _ if cinema => "还可以管理和备份预设",
                    Density::Simple => "还有模式参数、手感调节、屏蔽、高级等设置 ——",
                    _ => "还有预设管理、屏蔽、高级等设置 ——",
                }));
                if ui.add(th.ghost_button("显示更多")).clicked() {
                    st.density = match st.density {
                        Density::Simple => Density::Pro,
                        _ => Density::All,
                    };
                }
            });
        }
    }

    /// 一行说清"现在对谁生效"，右侧给「管理名单」跳转。
    ///
    /// 为什么不做成卡片: 主版那张卡里有"名单来源（连发那份 / 单独一份）"这种
    /// 简版不存在的概念；简版把完整管理放进独立页签，这里只留结论与入口，
    /// 首屏因此少一张卡、少一次理解成本。
    fn scope_row(
        &self,
        ui: &mut egui::Ui,
        th: &Theme,
        audio: &AudioHapticsConfig,
        tele: &Option<AudioTelemetry>,
        st: &mut LiteState,
    ) {
        // macro 来源时要读连发那份列表，必须走 backend 快照
        let entries = if audio.whitelist_source.eq_ignore_ascii_case("custom") {
            audio.whitelist_processes.len()
        } else {
            effective_whitelist_count(self)
        };
        let filtering = audio.whitelist_enabled;
        let fg = tele
            .as_ref()
            .map(|t| file_name(&t.wl_foreground))
            .filter(|s| !s.is_empty());

        let (color, text) = if !filtering {
            (
                th.warn,
                "生效范围：听整个电脑（名单暂不生效）".to_string(),
            )
        } else if entries == 0 {
            (
                th.hint,
                "生效范围：名单为空，当前所有程序都生效".to_string(),
            )
        } else {
            let who = match fg {
                Some(f) => format!("当前 {f}"),
                None => "切到目标程序即可生效".to_string(),
            };
            (
                th.good,
                format!("生效范围：名单里的 {entries} 个程序 · {who}"),
            )
        };

        ui.add_space(SP_XS);
        ui.horizontal(|ui| {
            widgets::status_dot(ui, color, false, 3.5);
            ui.add_space(SP_XS);
            ui.label(egui::RichText::new(text).size(12.0).color(th.text_weak));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(th.ghost_button("管理名单 ›")).clicked() {
                    st.page = LitePage::Whitelist;
                }
            });
        });
    }
}

/* ═══════════════════════ 门槛开关 ═══════════════════════ */

/// 三档详细程度。用主版同款分段控件（`widgets::mode_segment`），
/// 与音频模式共用分段选择器。
fn density_bar(ui: &mut egui::Ui, th: &Theme, st: &mut LiteState, cinema: bool) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("显示").size(12.5).color(th.text_weak));
        ui.add_space(SP_XS);
        let idx = match st.density {
            Density::Simple => 0,
            Density::Pro => 1,
            Density::All => 2,
        };
        if let Some(pick) = widgets::mode_segment(
            ui,
            th,
            idx,
            &["简单", "进阶", "全部"],
            &[
                "简单：只显示最常用的几块（开关 / 模式 / 预设 / 实时）",
                if cinema { "进阶：调节总强度和左右力度" } else { "进阶：再加模式参数与手感调节" },
                if cinema { "全部：再加预设管理与备份分享" } else { "全部：再加预设管理、备份分享、屏蔽与高级" },
            ],
            "lite_density_segment",
            216.0,
        ) {
            st.density = match pick {
                0 => Density::Simple,
                1 => Density::Pro,
                _ => Density::All,
            };
        }
        ui.add_space(SP_S);
        ui.label(th.hint_text(match st.density {
            Density::Simple => "默认只看常用的，功能一个没少",
            Density::Pro if cinema => "可分别调节左右震动力度",
            Density::Pro => "模式专属参数 + 手感调节已展开",
            Density::All => "与完整版音频页一致的完整参数",
        }));
    });
}

/// 分组小标题（比主版 `group_head` 轻一档，用于「进阶 / 全部」分隔）。
fn section_head(ui: &mut egui::Ui, th: &Theme, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .size(12.5)
            .strong()
            .family(Theme::font_bold())
            .color(th.text_weak),
    );
    ui.add_space(SP_S);
    widgets::hairline(ui, th);
    ui.add_space(SP_M);
}
