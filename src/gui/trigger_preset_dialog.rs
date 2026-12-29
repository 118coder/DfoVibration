use crate::backend::BackendService;
use crate::config::{TRIGGER_PRESET_SLOTS, TriggerRumblePreset};

use super::theme::{SP_XS, Theme};
use super::egui;

/// 扳机预设卡片的即时编辑态（只存在 egui 内存，不落盘；预设本身存 config）。
#[derive(Clone)]
struct PresetState {
    /// 下拉框当前选中的槽位
    slot: usize,
    /// 是否展开「命名 + 保存/取消」输入行
    editing: bool,
    /// 命名输入框内容
    name: String,
    /// 操作反馈（如「已切换到『战斗』」）
    notice: Option<String>,
    /// 错误提示
    error: Option<String>,
}

/// 生成下拉框里每个槽的显示文本。
fn slot_label(index: usize, entry: &TriggerRumblePreset) -> String {
    if entry.settings.is_some() {
        format!("{} · {}", index + 1, entry.name)
    } else {
        format!("{} · 空", index + 1)
    }
}

pub(super) fn preset_bar(ui: &mut egui::Ui, th: &Theme, backend: &BackendService, status: &str) {
    let id = ui.id().with("trigger_presets_v2");
    let entries = backend.with_config(|config| config.trigger_rumble_presets.clone());

    // 首次进入：默认选中第一个已保存的槽；之后记住用户的选择。
    let mut state = ui.data(|data| data.get_temp::<PresetState>(id)).unwrap_or_else(|| {
        let slot = entries.iter().position(|e| e.settings.is_some()).unwrap_or(0);
        PresetState {
            slot,
            editing: false,
            name: entries[slot].name.clone(),
            notice: None,
            error: None,
        }
    });
    if state.slot >= TRIGGER_PRESET_SLOTS {
        state.slot = 0;
    }

    // (是否保存, 槽位, 名称) —— 闭包内只记录意图，读写放在闭包外执行。
    let mut action: Option<(bool, usize, String)> = None;

    th.card_with_actions(
        ui,
        Some("扳机配置"),
        |ui| {
            th.badge(ui, status, th.hint, th.card_alt);
        },
        |ui| {
        // 一行：下拉框（列出 5 槽，点选即切换）+ 读取/保存两个明确按钮。
        // 三种入口并存：下拉快速切换、读取按钮读当前选中槽、保存按钮就地命名。
        ui.horizontal(|ui| {
            ui.label(th.weak("配置槽位"));
            egui::ComboBox::from_id_source(id.with("preset_combo"))
                .selected_text(slot_label(state.slot, &entries[state.slot]))
                .width(180.0)
                .show_ui(ui, |ui| {
                    for (index, entry) in entries.iter().enumerate() {
                        if ui
                            .selectable_label(state.slot == index, slot_label(index, entry))
                            .clicked()
                        {
                            state.slot = index;
                            state.editing = false;
                            state.error = None;
                            action = Some((false, index, entry.name.clone()));
                        }
                    }
                });

            // 「读取配置」：把下拉当前选中的槽读回（老用户习惯的明确入口）
            if ui.add(th.secondary_button("读取配置")).clicked() {
                state.editing = false;
                state.error = None;
                action = Some((false, state.slot, entries[state.slot].name.clone()));
            }

            // 「保存配置」：就地展开命名行（老按钮名，行为不变）
            if ui.add(th.primary_button("保存配置")).clicked() {
                state.editing = true;
                state.name = entries[state.slot].name.clone();
                state.error = None;
            }
        });

        // 就地命名行：点「保存」后展开，不弹二级窗口
        if state.editing {
            ui.add_space(SP_XS);
            ui.horizontal(|ui| {
                ui.label(th.hint_text("名称"));
                ui.add(
                    egui::TextEdit::singleline(&mut state.name)
                        .char_limit(32)
                        .desired_width(180.0)
                        .hint_text("输入预设名"),
                );
                let can_save = !state.name.trim().is_empty()
                    && state.name.trim().chars().count() <= 32;
                if ui.add_enabled(can_save, th.primary_button("确认")).clicked() {
                    action = Some((true, state.slot, state.name.trim().to_owned()));
                }
                if ui.add(th.secondary_button("取消")).clicked() {
                    state.editing = false;
                    state.error = None;
                }
            });
            ui.add_space(SP_XS);
            ui.label(th.hint_text("保存当前左右扳机的开关、曲线、模式与延续时间。"));
        }

        if let Some(notice) = &state.notice {
            ui.add_space(SP_XS);
            ui.label(th.hint_text(notice));
        }
        if let Some(error) = &state.error {
            ui.colored_label(th.bad, error);
        }
        },
    );

    // 执行实际读写（放在闭包外，避免与 backend 的借用冲突）
    if let Some((is_save, slot, name)) = action {
        let result = if is_save {
            backend.save_trigger_preset(slot, &name)
        } else {
            backend.load_trigger_preset(slot)
        };
        match result {
            Ok(()) => {
                let verb = if is_save { "已保存到" } else { "已切换到" };
                let label = if is_save {
                    name.clone()
                } else {
                    slot_label(slot, &entries[slot])
                };
                if is_save {
                    state.editing = false;
                }
                state.notice = Some(format!("{verb}「{label}」"));
                state.error = None;
            }
            Err(error) => {
                state.error = Some(format!(
                    "{}失败：{error}",
                    if is_save { "保存" } else { "读取" }
                ));
            }
        }
    }

    ui.data_mut(|data| data.insert_temp(id, state));
}
