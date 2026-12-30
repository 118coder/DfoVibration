//! 白名单页: 进程过滤的列表管理 (启用总开关 + 添加/浏览/删除)。
//!
//! 与「设置 → 白名单」编辑同一份 config.process_whitelist;
//! 所有修改实时落盘并 reload_config, 立即生效。

use crate::gui::SorahkGui;
use crate::gui::theme::{self, Theme};
use crate::gui::widgets;
use eframe::egui;

impl SorahkGui {
    pub(super) fn render_whitelist_page(&mut self, ui: &mut egui::Ui) {
        let th = self.theme();
        /* ★R2.14: 开关/模式/列表帧首从 backend 收集 (增删改走 whitelist_* 提交) */
        let (enabled, simple, whitelist) = self.backend.with_config(|c| {
            (
                c.whitelist_enabled,
                c.whitelist_simple_mode,
                c.process_whitelist.clone(),
            )
        });
        let count = whitelist.len();

        /* 卡1: 过滤总开关 + 匹配模式 + 内嵌提示 */
        th.card_with_actions(
            ui,
            Some("进程过滤"),
            |ui| {
                if ui
                    .add(th.status_pill(
                        if enabled { "过滤 · 开启" } else { "过滤 · 关闭" },
                        if enabled { th.good } else { th.hint },
                        if enabled { th.good_soft } else { th.faint },
                    ))
                    .clicked()
                {
                    let _ =
                        self.backend
                            .update_config(crate::ui_api::Commit::Reload, |c| {
                                c.whitelist_enabled = !enabled;
                            });
                }
            },
            |ui| {
                ui.label(th.weak(if enabled {
                    "只有列表内的进程会响应连发；比如只添加 dnf.exe，切到浏览器时连发自动暂停。"
                } else {
                    "当前所有进程都会响应连发（列表保留，重新开启即恢复过滤）。"
                }));
                ui.add_space(theme::SP_S);
                th.panel(ui, None, |ui| {
                    ui.label(th.hint_text(
                        "条目可以是进程名（匹配任意位置的同名程序）或完整路径（同名但版本不同时用「浏览…」分别登记）。",
                    ));
                });
                ui.add_space(theme::SP_S);
                /* ★v24.40: 简易/精细模式切换 (点击即生效) */
                ui.horizontal(|ui| {
                    if ui
                        .add(th.status_pill(
                            if simple { "匹配 · 简易" } else { "匹配 · 精细" },
                            if simple { th.warn } else { th.good },
                            if simple { th.warn_soft } else { th.good_soft },
                        ))
                        .clicked()
                    {
                        let _ =
                            self.backend
                                .update_config(crate::ui_api::Commit::Reload, |c| {
                                    c.whitelist_simple_mode = !simple;
                                });
                    }
                    ui.label(th.hint_text(if simple {
                        "只认文件名 —— 条目与进程都按文件名比对，换目录/换盘不失效 (旧版行为)"
                    } else {
                        "路径条目精确到完整路径 —— 同名不同版本的 exe 各归各 (双版本场景)"
                    }));
                });
            },
        );

        /* 卡2: 进程列表 (标题行右侧计数徽章) */
        th.card_with_actions(
            ui,
            Some("进程列表"),
            |ui| {
                th.badge(ui, &format!("{} 个", count), th.accent_text, th.accent_soft);
            },
            |ui| {
                /* 添加行: 输入框吃满剩余宽度 + 添加 + 浏览 */
                ui.horizontal(|ui| {
                    /* ★v20.6: 显性输入框 (描边清晰, 一眼可见可输入) */
                    let input_w = (ui.available_width() - 180.0).max(200.0);
                    th.text_input(
                        ui,
                        &mut self.new_whitelist_name,
                        "输入进程名或完整路径（如 dnf.exe）",
                        input_w,
                        egui::Id::new("new_whitelist_name"),
                    );
                    if ui.add(th.primary_button("＋ 添加")).clicked() {
                        let name = self.new_whitelist_name.trim().to_string();
                        if name.is_empty() {
                            self.whitelist_error = Some("请输入进程名".into());
                        } else if whitelist
                            .iter()
                            .any(|x| x.eq_ignore_ascii_case(&name))
                        {
                            self.whitelist_error = Some(format!("「{}」已在白名单中", name));
                        } else {
                            let _ = self.backend.whitelist_add(&name);
                            self.new_whitelist_name.clear();
                            self.whitelist_error = None;
                        }
                    }
                    if ui.add(th.secondary_button("浏览…")).clicked() {
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("Executable", &["exe"])
                            .set_title("选择进程的可执行文件")
                            .pick_file()
                        {
                            /* ★登记完整路径 (不再截成文件名): 同名不同版本的 exe
                             * (如 A 版/B 版 DFO.exe) 可各登记一条, 按路径精确匹配。 */
                            let entry = path.to_string_lossy().to_string();
                            if whitelist
                                .iter()
                                .any(|x| x.eq_ignore_ascii_case(&entry))
                            {
                                self.whitelist_error =
                                    Some(format!("「{}」已在白名单中", entry));
                            } else {
                                let _ = self.backend.whitelist_add(&entry);
                                self.whitelist_error = None;
                            }
                        }
                    }
                });
                if let Some(err) = &self.whitelist_error {
                    ui.label(egui::RichText::new(err).size(12.0).color(th.bad));
                }
                ui.add_space(theme::SP_S);

                /* 列表: 粗体进程名 + 右对齐移除按钮 */
                if whitelist.is_empty() {
                    th.panel(ui, None, |ui| {
                        ui.vertical_centered(|ui| {
                            ui.add_space(theme::SP_M);
                            let (icon_rect, _) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::hover());
                            widgets::Icon::Shield.paint(ui.painter(), icon_rect, th.hint);
                            ui.add_space(theme::SP_XS);
                            ui.label(egui::RichText::new("列表为空").size(13.5).strong().color(th.heading));
                            ui.label(th.hint_text("当前所有进程都可以使用连发和震动"));
                            ui.add_space(theme::SP_M);
                        });
                    });
                } else {
                    let mut remove: Option<usize> = None;
                    for (i, name) in whitelist.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                /* 路径条目: 文件名粗体 + 小字路径; 纯进程名: 只显示名字 */
                                let filename = name.rsplit(['\\', '/']).next().unwrap_or(name);
                                ui.label(
                                    egui::RichText::new(filename)
                                        .size(13.0)
                                        .color(th.text)
                                        .family(Theme::font_bold()),
                                );
                                if filename.len() < name.len() {
                                    ui.label(
                                        egui::RichText::new(name)
                                            .size(11.0)
                                            .color(th.text_weak),
                                    );
                                }
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let del = ui.add_sized(
                                        [26.0, 22.0],
                                        egui::Button::new(
                                            egui::RichText::new("✕").size(12.0).color(th.text_weak),
                                        )
                                        .fill(th.faint)
                                        .corner_radius(egui::CornerRadius::same(6)),
                                    );
                                    if del.on_hover_text("从白名单移除").clicked() {
                                        remove = Some(i);
                                    }
                                },
                            );
                        });
                        ui.add_space(theme::SP_XS);
                    }
                    if let Some(i) = remove {
                        if let Some(name) = whitelist.get(i) {
                            let name = name.clone();
                            let _ = self.backend.whitelist_remove(&name);
                            self.whitelist_error = None;
                        }
                    }
                    ui.label(th.hint_text("移除后该进程立即恢复响应连发。"));
                }
            },
        );

        th.panel(ui, None, |ui| {
            ui.label(th.hint_text(
                "修改实时保存并立即生效，无需重启；与「设置 → 白名单」编辑的是同一份列表。",
            ));
        });

        /* ★v24.19b: 手柄隐藏暂时下线 —— 卡片不渲染 (函数体已整体注释, 见下)。 */
        // self.render_hidhide_card(ui, &th);
    }

    /* ★v24.19b 手柄隐藏暂时下线 (2026-09-14 用户决策: 代码整体注释, 避免影响主功能)。
     * 未来重启: 取消本函数与下方调用点的注释即可。 */
    // /// ★v24.19 手柄隐藏 (HidHide) 卡片: 玩家开关 + 驱动/定位状态。
    // ///
    // /// 作用域就是上面的进程列表 —— 开启后**只有列表内的游戏**检测不到手柄
    // /// (不进原生手柄模式, 映射/震动照常); 其他程序与本软件不受影响。
    // fn render_hidhide_card(&mut self, ui: &mut egui::Ui, th: &Theme) {
    // /* 页面每帧都会渲染: 节流扫描 (10 秒一次) ——
    // * 学新路径 / 手柄热插拔后刷新驱动会话黑名单。 */
    // self.hidhide.maybe_scan(&mut self.config);
    // let learned_dirty = self.hidhide.take_learned_dirty();

    // let on = self.hidhide.is_on();
    // let driver_ok = self.hidhide.driver_installed();

    // th.card(ui, Some("手柄隐藏 (HidHide)"), |ui| {
    // ui.horizontal(|ui| {
    // if ui
    // .add(th.status_pill(
    // if on { "隐藏 · 开启" } else { "隐藏 · 关闭" },
    // if on { th.good } else { th.hint },
    // if on { th.good_soft } else { th.faint },
    // ))
    // .clicked()
    // {
    // self.hidhide.toggle(&mut self.config);
    // let _ = self.config.save_to_file("Config.toml");
    // }
    // ui.label(th.hint_text(if on {
    // "列表内的游戏将检测不到手柄"
    // } else {
    // "点击开启: 对列表内的游戏隐藏手柄"
    // }));
    // });
    // ui.add_space(theme::SP_XS);

    // /* 驱动状态行 */
    // if !driver_ok {
    // ui.horizontal(|ui| {
    // widgets::status_dot(ui, th.bad, true, 4.5);
    // ui.label(th.hint_text(
    // "未检测到 HidHide 驱动 —— 请先安装 (github.com/nefarius/HidHide)。装好后回到本页, 红点会在 10 秒内自动消失。",
    // ));
    // });
    // } else if on {
    // ui.horizontal(|ui| {
    // widgets::status_dot(ui, th.good, true, 4.5);
    // ui.label(th.hint_text(format!(
    // "生效中: 已对 {} 个设备实例隐身, {} 个游戏在隐藏范围",
    // self.hidhide.hidden_count(),
    // self.hidhide.resolved_count(),
    // )));
    // });
    // }

    // /* 错误/引导行 */
    // if let Some(err) = self.hidhide.error().map(|s| s.to_string()) {
    // ui.label(egui::RichText::new(err).size(12.0).color(th.bad));
    // }

    // /* 未定位的进程名 */
    // let unresolved: Vec<String> = self
    // .hidhide
    // .unresolved_names()
    // .iter()
    // .cloned()
    // .collect::<Vec<_>>();
    // if !unresolved.is_empty() {
    // ui.label(th.hint_text(format!(
    // "尚未定位完整路径: {} —— 启动一次该进程后会自动记住 (记得回来开启)",
    // unresolved.join("、"),
    // )));
    // }

    // ui.add_space(theme::SP_XS);
    // ui.label(th.hint_text(
    // "原理: HidHide 驱动在设备层对游戏隐身手柄, 游戏不再强制进入原生手柄模式。\
    // 只影响上方列表内的进程; 退出本软件立即恢复, 不需要卸载或重启。\
    // 若游戏已在运行, 需重启游戏才生效。",
    // ));
    // });

    // /* 学习表有更新 → 落盘 (放在 card 外, 借来的 th 已还) */
    // if learned_dirty {
    // let _ = self.config.save_to_file("Config.toml");
    // }
    // }
}
