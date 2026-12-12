use crate::backend::BackendService;
use crate::config::{TRIGGER_PRESET_SLOTS, TriggerRumblePreset};

use super::theme::{RADIUS_CARD, SP_M, SP_S, SP_XS, Theme};
use super::egui;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Save,
    Load,
}

impl Action {
    fn label(self) -> &'static str {
        match self {
            Self::Save => "保存配置",
            Self::Load => "读取配置",
        }
    }
}

#[derive(Clone)]
struct Dialog {
    action: Action,
    slot: usize,
    name: String,
    error: Option<String>,
}

pub(super) fn preset_bar(ui: &mut egui::Ui, th: &Theme, backend: &BackendService, status: &str) {
    let id = ui.id().with("trigger_presets");
    let notice_id = id.with("notice");
    let mut dialog = ui.data(|data| data.get_temp::<Dialog>(id));

    th.card_with_actions(ui, Some("扳机配置"), |ui| {
        for action in [Action::Load, Action::Save] {
            let button = match action {
                Action::Save => th.primary_button(action.label()),
                Action::Load => th.secondary_button(action.label()),
            };
            if ui.add(button).clicked() {
                let slot = backend.with_config(|config| {
                    let entries = &config.trigger_rumble_presets;
                    match action {
                        Action::Save => entries.iter().position(|entry| entry.settings.is_none()),
                        Action::Load => entries.iter().position(|entry| entry.settings.is_some()),
                    }.unwrap_or(0)
                });
                let name = backend.with_config(|config| config.trigger_rumble_presets[slot].name.clone());
                dialog = Some(Dialog { action, slot, name, error: None });
            }
        }
    }, |ui| {
        ui.label(th.hint_text(status));
        if let Some(notice) = ui.data(|data| data.get_temp::<String>(notice_id)) {
            ui.label(th.hint_text(notice));
        }
    });

    if let Some(mut dialog) = dialog {
        let entries = backend.with_config(|config| config.trigger_rumble_presets.clone());
        let response = egui::Modal::new(id.with("dialog"))
            .frame(
                egui::Frame::window(ui.style())
                    .fill(th.card)
                    .corner_radius(RADIUS_CARD)
                    .inner_margin(egui::Margin::same(16)),
            )
            .show(ui.ctx(), |ui| render_dialog(ui, th, &mut dialog, &entries));
        let mut close = response.should_close();
        if let Some(confirmed) = response.inner {
            if confirmed {
                let result = match dialog.action {
                    Action::Save => backend.save_trigger_preset(dialog.slot, &dialog.name),
                    Action::Load => backend.load_trigger_preset(dialog.slot),
                };
                match result {
                    Ok(()) => {
                        let name = if dialog.action == Action::Save {
                            dialog.name.trim()
                        } else {
                            &entries[dialog.slot].name
                        };
                        let verb = if dialog.action == Action::Save { "已保存" } else { "已读取" };
                        ui.data_mut(|data| data.insert_temp(notice_id, format!("{verb}「{name}」")));
                        close = true;
                    }
                    Err(error) => dialog.error = Some(format!("{}失败：{error}", dialog.action.label())),
                }
            } else {
                close = true;
            }
        }
        ui.data_mut(|data| {
            if close {
                data.remove::<Dialog>(id);
            } else {
                data.insert_temp(id, dialog);
            }
        });
    }
}

fn render_dialog(
    ui: &mut egui::Ui,
    th: &Theme,
    dialog: &mut Dialog,
    entries: &[TriggerRumblePreset; TRIGGER_PRESET_SLOTS],
) -> Option<bool> {
    ui.set_width(386.0);
    ui.label(th.h2(dialog.action.label()));
    ui.add_space(SP_M);
    ui.horizontal(|ui| {
        for (index, entry) in entries.iter().enumerate() {
            let occupied = entry.settings.is_some();
            let label = format!("配置 {}", index + 1);
            if ui.selectable_label(dialog.slot == index, label)
                .on_hover_text(if occupied { &entry.name } else { "空槽" }).clicked()
            {
                dialog.slot = index;
                dialog.name.clone_from(&entry.name);
                dialog.error = None;
            }
        }
    });

    let entry = &entries[dialog.slot];
    let occupied = entry.settings.is_some();
    ui.add_space(SP_M);
    let (confirm, available) = match dialog.action {
        Action::Save => {
            ui.label(th.hint_text("配置名称"));
            ui.add(egui::TextEdit::singleline(&mut dialog.name)
                .char_limit(32).desired_width(f32::INFINITY).hint_text("输入名称"));
            ui.add_space(SP_XS);
            ui.label(th.hint_text("保存当前左右扳机的开关、曲线、模式和延续时间。"));
            (if occupied { "覆盖保存" } else { "保存配置" }, !dialog.name.trim().is_empty())
        }
        Action::Load => {
            if occupied {
                ui.label(th.h2(&entry.name));
                ui.label(th.hint_text("读取后立即应用到左右扳机。"));
            } else {
                ui.label(th.hint_text("这栏还没有保存配置。"));
            }
            ("读取配置", occupied)
        }
    };

    if let Some(error) = &dialog.error {
        ui.add_space(SP_XS);
        ui.colored_label(th.bad, error);
    }
    ui.add_space(SP_S);
    ui.horizontal(|ui| {
        if ui.add_enabled(available, th.primary_button(confirm)).clicked() {
            Some(true)
        } else if ui.add(th.secondary_button("取消")).clicked() {
            Some(false)
        } else {
            None
        }
    }).inner
}
