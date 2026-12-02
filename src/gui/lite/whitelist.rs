//! Lite 白名单页 —— 生效范围 + 一个列表 + 两种添加方式。
//!
//! ## 与主版白名单页的差别
//! 主版那页回答的是"哪些程序允许**连发**"，所以有一堆进阶概念：
//! 简易/精细匹配、连发误触说明、路径条目。Lite 没有连发，这些全是噪音。
//! Lite 只回答一件事：**哪些程序会震**。
//!
//! 视觉上仍与主版完全一致：同一套 `th.card` / `selectable_label` /
//! `th.text_input` / `th.primary_button` / 行布局（粗体文件名 + 小字路径 + 右侧 ✕），
//! 只是把"匹配模式"这类连发专属控件去掉了。
//!
//! ## 两个关键简化（降低门槛）
//! 1. **「添加游戏」= 3 秒后捕获前台窗口**。Lite 用户找不到 exe 路径是常态，
//!    让他去资源管理器翻目录是最容易放弃的一步。点一下 → 切回游戏 → 自动入库。
//!    (按钮在自己窗口里，直接读前台只会读到本程序，所以必须倒计时。)
//! 2. **名单空 = 全部生效**，所以"我想全都震"不需要额外开关，清空即可。
//!
//! ## 名单归属
//! 显示的是**实际生效的那一份**（见 `super::effective_whitelist`）：
//! 默认跟随完整版的连发名单；一旦在 Lite 里增删，就整表落到
//! `audio_haptics.whitelist_processes`（`audio_whitelist_commit`），
//! 从此这份名单只属于音频震动，不会去改完整版的连发语义。

use std::time::{Duration, Instant};

use eframe::egui;

use crate::gui::SorahkGui;
use crate::gui::theme::{SP_S, SP_XS, Theme};
use crate::gui::widgets::{self, Icon};
use crate::state::AppState;

use super::{LiteState, effective_whitelist, file_name};

/// 捕获倒计时的秒数（留出切窗口的时间）。
const CAPTURE_SECS: u64 = 3;

impl SorahkGui {
    pub(super) fn lite_whitelist_page(
        &mut self,
        ui: &mut egui::Ui,
        th: &Theme,
        st: &mut LiteState,
    ) {
        // 倒计时到点 → 真的去读前台进程
        self.poll_capture(st);

        let (list, from_macro) = effective_whitelist(self);
        let filtering = self
            .backend
            .with_config(|c| c.audio_haptics.whitelist_enabled);
        let capturing = st.capture_at.is_some();

        /* ── 卡 1: 生效范围 (与主版白名单卡同款二选一) ── */
        let mut set_filter: Option<bool> = None;
        th.card_with_actions(
            ui,
            Some("生效范围"),
            |ui| {
                th.badge(
                    ui,
                    if filtering {
                        "当前：只听名单"
                    } else {
                        "当前：听整个电脑"
                    },
                    if filtering { th.accent_text } else { th.text_weak },
                    if filtering { th.accent_soft } else { th.faint },
                );
            },
            |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .selectable_label(
                            filtering,
                            egui::RichText::new("只听名单里的游戏").size(13.0).strong(),
                        )
                        .on_hover_text(
                            "推荐：只有名单里的游戏在前台时才读它的声音，\nQQ 音乐 / 网页视频 / 语音一律不理。",
                        )
                        .clicked()
                        && !filtering
                    {
                        set_filter = Some(true);
                    }
                    ui.add_space(SP_S);
                    if ui
                        .selectable_label(
                            !filtering,
                            egui::RichText::new("听整个电脑").size(13.0).strong(),
                        )
                        .on_hover_text("任何程序在放声音都读：游戏 + 音乐 + 视频 + 语音。")
                        .clicked()
                        && filtering
                    {
                        set_filter = Some(false);
                    }
                });
                ui.add_space(SP_S);
                ui.label(th.hint_text(if filtering {
                    "只让名单里的游戏触发震动；名单是空的就先听整个电脑，不会没声音。"
                } else {
                    "现在听整个电脑的声音（音乐、视频、语音全算）—— 下面的名单暂不生效。"
                }));
            },
        );

        if let Some(on) = set_filter {
            let _ = self
                .backend
                .update_audio_config(|a| a.whitelist_enabled = on);
            st.say(if on {
                "已改为「只听名单里的游戏」"
            } else {
                "已改为「听整个电脑」"
            });
        }

        /* ── 卡 2: 名单 ── */
        th.card_with_actions(
            ui,
            Some("名单"),
            |ui| {
                th.badge(ui, &format!("{} 个", list.len()), th.accent_text, th.accent_soft);
            },
            |ui| {
                /* 添加行: 捕获当前游戏 (主按钮) + 从文件选择 (兜底) */
                ui.horizontal(|ui| {
                    let label = if capturing {
                        format!("{} 秒后捕获…（现在切到游戏）", remaining_secs(st).max(1))
                    } else {
                        "＋ 添加游戏".to_string()
                    };
                    let btn = if capturing {
                        th.secondary_button(&label)
                    } else {
                        th.primary_button(&label)
                    };
                    if ui
                        .add_sized([196.0, 34.0], btn)
                        .on_hover_text(
                            "点一下，然后 3 秒内切到游戏窗口（Alt+Tab 或点任务栏）。\n\
                             时间到了会自动把那个游戏的 exe 名字加进来 —— 不用你去翻安装目录。",
                        )
                        .clicked()
                    {
                        st.capture_at = Some(Instant::now() + Duration::from_secs(CAPTURE_SECS));
                    }

                    if ui
                        .add_sized([120.0, 34.0], th.secondary_button("从文件选择…"))
                        .on_hover_text("知道游戏装在哪的话，直接选它的 exe。")
                        .clicked()
                        && let Some(path) = rfd::FileDialog::new()
                            .add_filter("Executable", &["exe"])
                            .set_title("选择游戏的可执行文件")
                            .pick_file()
                    {
                        let name = file_name(&path.to_string_lossy());
                        self.lite_wl_add(&name, st);
                    }
                });

                if from_macro && !list.is_empty() {
                    ui.add_space(SP_S);
                    ui.label(th.hint_text(format!(
                        "这份名单和完整版的「连发白名单」是同一份（{} 个）。在这里增删会自动改成简版专用名单。",
                        list.len()
                    )));
                }

                ui.add_space(SP_S);

                /* 列表: 与主版白名单页同一行布局 (粗体文件名 + 小字路径 + 右侧 ✕) */
                if list.is_empty() {
                    widgets::empty_state(
                        ui,
                        th,
                        Icon::SoundWave,
                        "还没有添加游戏",
                        &[
                            "现在所有程序的声音都会让手柄震动。",
                            "点上面的「＋ 添加游戏」，切回游戏等 3 秒就行。",
                        ],
                    );
                    return;
                }

                let mut remove: Option<String> = None;
                for entry in &list {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            let filename = file_name(entry);
                            ui.label(
                                egui::RichText::new(&filename)
                                    .size(13.0)
                                    .family(Theme::font_bold())
                                    .color(th.text),
                            );
                            if filename.len() < entry.len() {
                                ui.label(
                                    egui::RichText::new(entry).size(11.0).color(th.text_weak),
                                );
                            }
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let del = ui
                                .add_sized(
                                    [26.0, 22.0],
                                    egui::Button::new(
                                        egui::RichText::new("✕").size(12.0).color(th.text_weak),
                                    )
                                    .fill(th.faint)
                                    .corner_radius(egui::CornerRadius::same(6)),
                                )
                                .on_hover_text("从名单移除");
                            if del.clicked() {
                                remove = Some(entry.clone());
                            }
                        });
                    });
                    ui.add_space(SP_S);
                }
                if let Some(entry) = remove {
                    self.lite_wl_remove(&entry, st);
                }

                ui.add_space(SP_XS);
                ui.label(th.hint_text("改完即时保存，不用重启。清空名单 = 所有程序都生效。"));
            },
        );

        ui.add_space(SP_XS);
        ui.label(th.hint_text(
            "提示：名单只影响音频震动，不会影响完整版的连发与映射。",
        ));
    }

    /* ── 捕获 ─────────────────────────────────────────────── */

    /// 倒计时到点后读前台进程并入库。
    fn poll_capture(&mut self, st: &mut LiteState) {
        let Some(deadline) = st.capture_at else {
            return;
        };
        if Instant::now() < deadline {
            return;
        }
        st.capture_at = None;

        let Some(probe) = AppState::foreground_probe() else {
            st.say("没读到前台窗口，请先切到游戏再点一次");
            return;
        };
        let name = probe
            .name
            .clone()
            .or_else(|| probe.path.as_deref().map(file_name))
            .unwrap_or_default();
        if name.is_empty() {
            st.say("读不到前台程序名（可能是管理员权限的游戏），请用「从文件选择…」");
            return;
        }
        // 捕获到的还是自己 = 用户没切窗口
        if is_self_exe(&name) {
            st.say("捕获到的还是本程序 —— 先切到游戏窗口，再点「添加游戏」");
            return;
        }
        self.lite_wl_add(&name, st);
    }

    /// 加一条 (重复则提示; 自动把来源切成简版专用名单)。
    fn lite_wl_add(&mut self, entry: &str, st: &mut LiteState) {
        let (list, _) = effective_whitelist(self);
        if list.iter().any(|e| e.eq_ignore_ascii_case(entry)) {
            st.say(format!("「{entry}」已经在名单里了"));
            return;
        }
        let mut next = list;
        next.push(entry.to_string());
        match self.backend.audio_whitelist_commit(next) {
            Ok(()) => st.say(format!("已添加「{entry}」—— 只有它会在震动")),
            Err(e) => st.say(format!("添加失败：{e}")),
        }
    }

    /// 删一条。
    fn lite_wl_remove(&mut self, entry: &str, st: &mut LiteState) {
        let (list, _) = effective_whitelist(self);
        let next: Vec<String> = list
            .into_iter()
            .filter(|e| !e.eq_ignore_ascii_case(entry))
            .collect();
        match self.backend.audio_whitelist_commit(next) {
            Ok(()) => st.say(format!("已移除「{entry}」")),
            Err(e) => st.say(format!("移除失败：{e}")),
        }
    }
}

/// 倒计时剩余秒数 (向上取整)。
fn remaining_secs(st: &LiteState) -> u32 {
    st.capture_at
        .map(|d| {
            let left = d.saturating_duration_since(Instant::now());
            left.as_secs() as u32 + u32::from(left.subsec_millis() > 0)
        })
        .unwrap_or(0)
}

/// 这个名字是不是本程序自己。
fn is_self_exe(name: &str) -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|f| f.to_string_lossy().to_string()))
        .is_some_and(|me| me.eq_ignore_ascii_case(name))
}
