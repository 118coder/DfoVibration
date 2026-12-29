//! ★R2.2 音频震动页 —— 界面重排版 (只动排版与视觉, 引擎/配置语义零改动)。
//!
//! 版面自上而下: ①状态头 (开关 + 状态 + 快捷自检/校准) → ②校准建议条 →
//! ③预设宫格 → ④实时监测 (A/B/C: 频谱/马达/统计/判定; D: 左右马达电平) →
//! ⑤手感调节 (双列分组) → ⑥屏蔽选项 → ⑦只听指定游戏 → ⑧高级 (折叠) → ⑨说明。
//!
//! 设计口径 (用户验收要求: **所有设置必须看得懂**): 每个滑条都配一句"调大/调小会怎样"
//! 的人话提示, 术语 (门槛/gamma/attack) 一律不出现在界面上。
//!
//! 排版口径 (R2.2): 单列长条 → 分组卡片 + 双列网格; 大色块按钮 → 拨动开关;
//! 裸 selectable_label 列表 → 预设宫格 (选中有描边 + 勾); 默认滑条 → 自绘行
//! (图标 + 名称 + 右对齐数值 + 满宽滑轨 + 一句人话)。
//!
//! 数据流: 滑块 → `config.audio_haptics` 镜像 + `AudioHapState` 原子量即时生效 +
//! 脏标 (主循环 1s 去抖写 Config.toml); 引擎遥测 (`telemetry`) → 频谱/电平/判定显示。

use std::ops::RangeInclusive;

use eframe::egui;
use egui_phosphor::variants::regular as ic;

use crate::audio_haptics::mapping;
use crate::gui::theme::{SP_L, SP_M, SP_S, SP_XS, Theme};
use crate::gui::{widgets, SorahkGui};
use crate::update::APP_VERSION;
use crate::state::audio_state::{
    audio_status_name, AudioTelemetry, AUDIO_STATUS_OFF, AUDIO_STATUS_RUNNING,
    AUDIO_STATUS_WAIT_GAME, AUDIO_STATUS_WAIT_SOUND,
};

/// 滑条行: 名字/数值写在上一行, 滑轨满宽占下一行, 最后一句人话说明。
/// 返回是否被拖动 (★R2.14: 写入走 backend.update_audio_config —— config →
/// apply_config 镜像 → 去抖落盘 单一写路径; 读用帧首 gather 的 audio 快照)。
macro_rules! audio_slider {
    ($self:ident, $ui:ident, $th:ident, $audio:ident, $field:ident,
     $range:expr, $step:expr, $suffix:expr, $icon:expr, $label:expr, $hint:expr, $tip:expr) => {{
        let mut v = $audio.$field;
        let changed = slider_row(
            $ui, $th, $icon, $label, $hint, $tip, &mut v, $range, $step, $suffix,
        );
        if changed {
            $self.backend.update_audio_config(|a| a.$field = v);
        }
        changed
    }};
}

/// 带一句人话说明的复选框行 (★R2.14 写入走 backend)。
macro_rules! audio_check {
    ($self:ident, $ui:ident, $th:ident, $audio:ident, $field:ident, $label:expr, $hint:expr, $tip:expr) => {{
        let mut v = $audio.$field;
        let changed = check_row($ui, $th, &mut v, $label, $hint, $tip);
        if changed {
            $self.backend.update_audio_config(|a| a.$field = v);
        }
        changed
    }};
}

impl SorahkGui {
    /// ★R2.16b 模式卡（首屏精简版）: A/B/C/D 四档 + 一句话说明。
    ///
    /// 旧版这里一上来就摊 4 个滑杆 + 一大段小字, 新用户根本不知道该看哪。
    /// 现在参数全部收进「更多设置 → 模式参数」, 按当前模式只显示用得上的那几项。
    /// 纯算法, 无模型。A 模式 (smart_enabled=false) 输出与旧版逐字节一致。
    /// ★2026-12-06: D = 原版独立 Xbox 算法路线（非 B 增强层）。
    pub(super) fn audio_smart_card(
        &mut self,
        ui: &mut egui::Ui,
        th: &Theme,
        audio: &crate::config::AudioHapticsConfig,
        tele: &Option<AudioTelemetry>,
        running: bool,
    ) -> bool {
        use crate::audio_haptics::c_mode::{MUSIC_LOCK, MUSIC_UNKNOWN};
        use crate::state::audio_state::{
            resolve_algorithm_mode, AUDIO_ALGO_A, AUDIO_ALGO_B, AUDIO_ALGO_C, AUDIO_ALGO_D,
        };
        let mut dirty = false;
        let mode =
            resolve_algorithm_mode(audio.audio_algorithm_mode.as_deref(), audio.smart_enabled);
        let (is_a, is_b, is_c, is_d) = (
            mode == AUDIO_ALGO_A,
            mode == AUDIO_ALGO_B,
            mode == AUDIO_ALGO_C,
            mode == AUDIO_ALGO_D,
        );
        th.card(ui, Some("震动模式"), |ui| {
            /* 分段选择器: 与极简模式共用 widgets::mode_segment, 三段互斥一眼可见。
             * 宽度自适应 (最多 420), 窄窗口下也不会挤成一团。 */
            let seg_w = ui.available_width().min(420.0).max(240.0);
            let sel = if is_a { 0 } else if is_b { 1 } else if is_c { 2 } else { 3 };
            if let Some(picked) = widgets::mode_segment4(
                ui,
                th,
                sel,
                &["A 经典", "B 智能", "C 事件", "D XBOX 音频"],
                &[
                    "原手感：声音直接映射成震动，和老版本逐字节一致。没有专属参数。",
                    "智能：判断声音远近与高低，近的更猛更脆、远的更轻。不装模型、不联网。",
                    "事件：在 B 上再分出「一记一记」的冲击，纯算法压低 BGM 背景。",
                    "XBOX 音频：按左右声音驱动马达，提供自然、强劲、轻柔等七种手感；切回时保留上次设置。",
                ],
                "audio_page_mode",
                seg_w,
            ) {
                let next = match picked {
                    0 => AUDIO_ALGO_A,
                    1 => AUDIO_ALGO_B,
                    2 => AUDIO_ALGO_C,
                    _ => AUDIO_ALGO_D,
                };
                self.backend.set_audio_algorithm_mode(next);
                // 模式快照由后端一次保存/恢复，绘制不能再改标签或套默认档。
                ui.ctx().request_repaint();
                dirty = true;
            }

            // 选中档的一句话说明放在按钮下方 (先选模式再看解释, 符合操作顺序)
            ui.add_space(SP_XS);
            let one_liner = if is_a {
                "原手感：声音怎么响，手柄就怎么震。想调整体力度，到「手感调节」里拖滑条。"
            } else if is_b {
                "智能：近的声音更猛更脆、收得快；远的更轻、拖尾长。"
            } else if is_c {
                "事件：在 B 的基础上再分出「一记一记」的冲击，并压低 BGM 背景。"
            } else if is_d {
                "XBOX 音频：先选喜欢的手感，再微调力度。各模式会分别记住你的预设和参数。"
            } else {
                "事件：在 B 的基础上再分出「一记一记」的冲击，并压低 BGM 背景。"
            };
            ui.label(th.hint_text(one_liner));
            if is_b || is_c {
                ui.label(th.hint_text(
                    "切换窗口的时候产生震动是正常的，是智能算法正在提取样本进行重新识别",
                ));
            }
            ui.add_space(SP_XS);
            if !is_a && !dirty {
                let mut test = audio.separation_test.enabled(mode);
                if check_row(
                    ui, th, &mut test, "新算法测试",
                    "减少对白引起的震动，尽量保留打击和技能音效。",
                    "只影响震动，不改变听到的声音。B、C、D 分别记忆；取消勾选即用原算法。",
                ) {
                    self.backend.update_audio_config(|a| a.separation_test.set(mode, test));
                    dirty = true;
                }
            }
            /* 首屏只留一行状态: 运行/等待一句话, 详细判定在下面「实时监测」卡片,
             * 详细参数在「更多设置 → 模式参数」。
             * 总开关关着时这里干脆不显示状态 —— 上面 hero 卡已经说了"未开启",
             * 再说一遍既重复又容易和旧版的"运行中"文案打架。 */
            if running && let Some(t) = tele {
                let line = if is_c {
                    let music_txt = match t.c_music_state {
                        MUSIC_LOCK => "BGM 锁定",
                        MUSIC_UNKNOWN => "过渡中",
                        _ => "未锁定",
                    };
                    format!(
                        "运行中 · {}（置信 {:.2}）{}",
                        music_txt,
                        t.c_conf,
                        if t.c_degraded { " · 已降级到 B" } else { "" }
                    )
                } else if t.smart_active || is_d {
                    format!("运行中 · 左/右马达 {:.0}% / {:.0}%", t.level_l * 100.0, t.level_r * 100.0)
                } else {
                    "运行中 · 智能层未参与输出".to_string()
                };
                ui.label(th.hint_text(line));
            }
        });
        dirty
    }

    /// ★R2.25 DFO 混合震动卡片: 仅 DFO 玩家可见 (config.dfo_player)。
    ///
    /// 玩法: DLL 战斗事件当门控 (没有 DLL 事件就不震), 音频信号塑造轻重/节奏;
    /// 同一时刻两者都震时按「DLL 震动接收强度」混合 —— 默认 0% 纯音频优先,
    /// 100% 纯 DLL。严格同期: DLL 事件一停, 音频也立刻停, 不拖尾。
    pub(super) fn audio_hybrid_card(
        &mut self,
        ui: &mut egui::Ui,
        th: &Theme,
        audio: &crate::config::AudioHapticsConfig,
    ) -> bool {
        let dfo = self.backend.with_config(|c| c.dfo_player);
        if !dfo {
            return false; // 非 DFO 玩家: 整张卡片不出现
        }
        let mut dirty = false;
        th.card_with_actions(
            ui,
            Some("混合震动 · DFO"),
            |ui| {
                th.badge(
                    ui,
                    if audio.hybrid_enabled { "已开启" } else { "已关闭" },
                    if audio.hybrid_enabled { th.good } else { th.hint },
                    if audio.hybrid_enabled { th.good_soft } else { th.faint },
                );
            },
            |ui| {
                ui.label(th.hint_text(
                    "DLL 战斗事件负责「什么时候震」, 音频信号负责「震多重、什么节奏」。\n\
                     没有 DLL 事件时绝不震动 —— 背景音乐再响也不会误触发。",
                ));
                ui.add_space(SP_XS);
                dirty |= audio_check!(
                    self, ui, th, audio, hybrid_enabled,
                    "启用混合震动",
                    "开: 音频震动必须等 DLL 事件才出声; 关: 两路各自独立 (老行为)",
                    "混合模式专给 DFO 玩家: 用音频的细腻轻重补充 DLL 事件的震动层次。关闭后 A/B/C/D 模式与震动逻辑完全回到老样子。"
                );
                if audio.hybrid_enabled {
                    ui.add_space(SP_XS);
                    dirty |= audio_slider!(
                        self, ui, th, audio, dll_blend_pct, 0..=100u32, 1.0, "%",
                        ic::SLIDERS, "DLL 震动接收强度",
                        "滑块 = DLL 权重：0 纯音频 / 100 纯 DLL · 中间按比例混合",
                        "滑块决定 DLL 占多少权重: 0% = 纯音频(全职业/通用预设不参与混合), DLL 只负责扣扳机; 往右拉 DLL 权重逐步进来、音频方案仍主导; 100% = 音频方案被吃掉, 全程以 DLL 震动反馈为主。三档都只在 DLL 事件触发时才震。"
                    );
                    ui.add_space(SP_XS);
                    ui.label(th.hint_text(
                        "提示: 0% 与中间档沿用上方选中的 A/B/C/D 音频模式来解析声音; 100% 纯 DLL 档不吃音频模式 —— 想换手感就切上面的模式。",
                    ));
                }
            },
        );
        dirty
    }

    /// ★R2.16b 模式专属参数（收进「更多设置」）: 按当前模式只显示用得上的滑杆。
    ///
    /// - A 经典 = 没有专属参数, 只给一句人话, 不再白占版面
    /// - B 智能 = 智能增强强度 / 持续时间影响
    /// - C 事件 = B 的两项 + 事件层增强 / BGM 节奏抑制
    /// - D 原版 Xbox = 不显示 B/C 专属滑杆; 只说明预设锁定、可调输出倍率与 A/B 对比注意事项
    /// 参数语义与写入路径完全不变（仍走 audio_slider! → backend）。
    pub(super) fn audio_mode_params_card(
        &mut self,
        ui: &mut egui::Ui,
        th: &Theme,
        audio: &crate::config::AudioHapticsConfig,
        tele: &Option<AudioTelemetry>,
    ) -> bool {
        use crate::audio_haptics::c_mode::{MUSIC_LOCK, MUSIC_UNKNOWN};
        use crate::state::audio_state::{
            resolve_algorithm_mode, AUDIO_ALGO_A, AUDIO_ALGO_C, AUDIO_ALGO_D,
        };
        let mut dirty = false;
        let mode =
            resolve_algorithm_mode(audio.audio_algorithm_mode.as_deref(), audio.smart_enabled);

        th.card(ui, Some("模式参数（当前模式专属）"), |ui| {
            if mode == AUDIO_ALGO_A {
                ui.label(th.hint_text(
                    "A 经典模式没有专属参数 —— 声音怎么响就怎么震。这是刻意的：调到 0 的智能层就等于 A。想调整体力度请用本折叠区里的「手感调节」。",
                ));
                return;
            }

            /* ★2026-12-06: D = 原版独立 Xbox 算法，没有 B/C 的智能层/事件层滑杆。
             * 这里只做说明：预设决定响应，用户可调三个输出倍率，A/B 对比注意事项。 */
            if mode == AUDIO_ALGO_D {
                ui.label(th.hint_text(
                    "先选预设决定手感，再调总力度和左右力度。保存为自己的预设时，这些设置会一起保留。\n\
                     对比两档效果时，建议关闭游戏事件震动，避免其他震动叠加。",
                ));
                return;
            }

            // B、C 共用的两项
            split_cols(ui, 2, SP_L, |ui, i| {
                if i == 0 {
                    dirty |= audio_slider!(self, ui, th, audio, smart_strength_pct, 0..=100u32, 5.0, "%",
                        ic::LIGHTNING, "智能增强强度",
                        "调 0 = 自动回到 A 手感；调大差异更明显",
                        "智能层和经典手感的混合比例。调到 0 就等于完全关掉智能增强（和 A 模式一模一样），想对比效果就拖到 0 再拖回来。B/C 模式通用。"
                    );
                } else {
                    dirty |= audio_slider!(self, ui, th, audio, smart_duration_pct, 0..=100u32, 5.0, "%",
                        ic::WIND, "持续时间影响",
                        "调大：近音更短促、远音余韵更长",
                        "控制智能层对震动持续时间的改写力度。调 0 = 只改强度和左右马达分配，不改收尾快慢。B/C 模式通用。"
                    );
                }
            });

            // C 专属两项: 只有切到 C 才出现
            if mode == AUDIO_ALGO_C {
                ui.add_space(SP_S);
                group_head(ui, th, "C 事件模式专属");
                split_cols(ui, 2, SP_L, |ui, i| {
                    if i == 0 {
                        dirty |= audio_slider!(self, ui, th, audio, c_upgrade_pct, 0..=100u32, 5.0, "%",
                            ic::LIGHTNING, "事件层增强",
                            "调 0 = 等同 B 模式；调大事件冲击更明显",
                            "C 模式相对 B 的升级强度：0% 时 C 完全旁路（输出和 B 一模一样），100% 为完整事件层。想对比 B/C 差别就拖到 0 再拖回来。"
                        );
                    } else {
                        dirty |= audio_slider!(self, ui, th, audio, c_sustain_suppress_pct, 0..=100u32, 5.0, "%",
                            ic::WIND, "BGM 节奏抑制",
                            "调大：锁定 BGM 后背景压得更狠；调小：背景保留更多",
                            "识别到高置信 BGM（多证据锁定）后，对持续背景震动的最大压制比例。技能音/受击音不受它影响，会自动逃逸。"
                        );
                    }
                });
            }

            /* 详细实时判定也收进来: 想看的人才看, 首屏不再堆两行技术数字 */
            if mode == AUDIO_ALGO_C {
                if let Some(t) = tele {
                    let music_txt = match t.c_music_state {
                        MUSIC_LOCK => "BGM 锁定",
                        MUSIC_UNKNOWN => "过渡中",
                        _ => "未锁定",
                    };
                    let evt_txt = match t.c_event_state {
                        1 | 2 => "事件中",
                        3 => "收尾",
                        _ => "空闲",
                    };
                    ui.add_space(SP_S);
                    ui.label(th.hint_text(format!(
                        "C 实时：{}（置信 {:.2}） · 节拍锁 {} · 事件 {}{}",
                        music_txt,
                        t.c_conf,
                        if t.c_beat_lock { "✓" } else { "—" },
                        evt_txt,
                        if t.c_degraded { " · 已降级到 B" } else { "" }
                    )));
                }
            }
        });
        dirty
    }

    /// 当前引擎参数 → 自定义预设条目 (「保存为」快照用; ★R2.14 读帧首 gather)。
    fn snapshot_config_entry(audio: &crate::config::AudioHapticsConfig, name: &str) -> crate::config::AudioPresetConfig {
        crate::config::AudioPresetConfig::from_audio(audio, name)
    }

    /// 把预设条目写进 config 引擎字段 (不改 enabled / 白名单), 即时生效 + 落盘。
    /// ★R2.14: 走 backend.apply_audio_preset_entry (config → 镜像 → 立即落盘)。
    fn apply_preset_entry(&mut self, e: &crate::config::AudioPresetConfig) {
        if let Err(err) = self.backend.apply_audio_preset_entry(e) {
            self.audio_export_msg = Some(format!("预设应用失败：{err}"));
        }
    }

    /// ★v24.61 应用预设: **同名自定义优先**, 否则内置 (对齐震动区
    /// pick_preset_for_apply 语义)。★R2.14: 收敛到 backend 单一实现。
    fn apply_audio_preset(&mut self, name: &str) -> bool {
        matches!(self.backend.apply_audio_preset_by_name(name), Ok(true))
    }

    /* ══════════════════════════════ 页面主体 ══════════════════════════════ */

    pub(super) fn render_audio_haptics_page(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let th = self.theme();
        /* ★R2.14 帧首 gather: config 子结构 clone + 遥测/状态/校准各取一次,
         * 之后整帧渲染只读局部、随时发 backend 命令 (写即镜像 + 去抖落盘)。 */
        let audio = self.backend.audio_frame();
        let enabled = audio.enabled;
        let status = self.backend.audio_status_code();
        let calib = self.backend.audio_calibration_result();
        let tele: Option<AudioTelemetry> = self.backend.audio_telemetry();

        /* ★R2.16b 分级排版 (用户拍板): 首屏只留 5 块 ——
         *   总开关 / A·B·C 模式 / 白名单开关 / 预设宫格 / 实时监测。
         * 其余 (模式参数、预设管理、手感调节、屏蔽、高级、说明) 全部收进
         * 一个「更多设置」折叠区, 默认收起。折叠状态由 egui 按 id_salt 记忆,
         * 不额外存字段; 所有写入路径与引擎逻辑零改动。 */
        // ① 开不开
        self.audio_hero(ui, &th, &tele, status, enabled);
        // ② 模式 (精简: A/B/C/D 四档 + 一句话 + 一行状态)
        if self.audio_smart_card(ui, &th, &audio, &tele, enabled && status == AUDIO_STATUS_RUNNING) {
            ctx.request_repaint();
            return; // 本帧其余控件不能再用切换前的配置快照写回。
        }
        // ★R2.25 混合震动卡片 (仅 DFO 玩家): 紧跟震动模式下方
        if self.audio_hybrid_card(ui, &th, &audio) {
            ctx.request_repaint();
            return; // 配置已写, 本帧后续控件用的旧快照失效
        }
        // 校准建议条 (有建议才出现, 属于"下一步该干什么", 留首屏)
        self.audio_calib_strip(ui, &th, calib);
        // ③ 听谁的声音（白名单开关）: 决定"这个功能对哪个游戏生效"
        self.audio_whitelist_card(ui, &th, &audio, &tele);
        // ④ 预设宫格
        self.audio_presets_card(ui, &th, &audio);
        // ⑤ 实时监测
        self.audio_monitor_card(ui, &th, &tele, enabled, &audio);

        ui.add_space(SP_M);
        egui::CollapsingHeader::new(
            egui::RichText::new("更多设置　（模式参数 · 手感调节 · 白名单细节 · 高级）")
                .size(13.0)
                .color(th.text_weak),
        )
        .id_salt("audio_more_settings")
        .default_open(false)
        .show(ui, |ui| {
            ui.add_space(SP_S);
            // 模式专属参数 (A 无 / B 两项 / C 四项 / D 仅说明)
            self.audio_mode_params_card(ui, &th, &audio, &tele);
            ui.add_space(SP_M);
            // 预设管理: 我的预设 / 备份分享, 并排两块
            split_cols(ui, 2, SP_L, |ui, i| {
                if i == 0 {
                    self.audio_user_presets_card(ui, &th, &audio);
                } else {
                    self.audio_backup_card(ui, &th, &audio);
                }
            });
            ui.add_space(SP_M);
            // 手感调节 → 屏蔽 → 高级 → 说明
            self.audio_tuning_card(ui, &th, &audio);
            self.audio_mask_card(ui, &th, &audio);
            self.audio_advanced_card(ui, &th, &audio);
            self.audio_notes_card(ui, &th);
        });

        let _ = ctx; // 状态点呼吸动画已负责请求重绘
    }

    /// ★R2.22 DFO智能震动页 (「非专业参数调整」分支专属):
    /// 默认方案固定 ACT1 特供；极简只留三件套 —— 全局震动强度 / 混合震动模式 / 音频震动。
    pub(super) fn render_dfo_smart_page(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let th = self.theme();
        let thv = &th;
        let audio = self.backend.audio_frame();

        th.card_with_actions(
            ui,
            Some("DFO智能震动"),
            |ui| {
                th.badge(ui, "ACT1 特供", th.good, th.good_soft);
            },
            |ui| {
                ui.label(th.hint_text(
                    "已按「ACT1 特供」方案配好：混合震动（DLL 权重 30%）+ 音频震动。\n\
                     这里只保留最常用的调节，其余专业参数由智能方案自动处理。",
                ));
            },
        );

        let mut dirty = false;
        th.card(ui, Some("常用调节"), |ui| {
            dirty |= audio_slider!(
                self, ui, thv, audio, smart_output_gain_pct, 0..=150u32, 1.0, "%",
                ic::SPEAKER_HIGH, "全局震动强度",
                "综合最终输出的震动强度：0 = 不震，100 = 原始强度",
                "音频震动与 DLL 震动混合（相加）之后的最终输出整体缩放：调大整体更猛，调小更温柔，100% 为原始强度。"
            );
            ui.add_space(SP_XS);
            dirty |= audio_check!(
                self, ui, thv, audio, hybrid_enabled,
                "混合震动模式",
                "开：DLL 事件决定何时震，音频塑形 + DLL 按权重混合；关：两路各自独立",
                "混合模式专给 DFO 玩家：DLL 事件门控 + 音频信号塑形。关闭后回到两路取大的老行为。"
            );
            if audio.hybrid_enabled {
                ui.add_space(SP_XS);
                dirty |= audio_slider!(
                    self, ui, thv, audio, dll_blend_pct, 0..=100u32, 1.0, "%",
                    ic::SLIDERS, "混合震动参数（DLL 权重）",
                    "0 纯音频 / 100 纯 DLL · 中间按比例混合",
                    "滑块决定 DLL 占多少权重：0% 纯音频（全职业/通用预设不参与混合），100% 以 DLL 震动为主，中间按比例补足。"
                );
            }
            ui.add_space(SP_XS);
            dirty |= audio_check!(
                self, ui, thv, audio, enabled,
                "音频震动",
                "开：按游戏声音驱动手柄；关：不采集声音",
                "音频震动总开关。混合震动需要它提供声音的节奏与轻重。"
            );
        });
        if dirty {
            ctx.request_repaint();
        }
    }

    /// 品牌只读展示，不把枚举到的设备当成当前震动目标。
    pub(super) fn pad_brand_line(&self, ui: &mut egui::Ui, th: &Theme) {
        let labels = self.backend.pad_labels();
        if !labels.is_empty() {
            ui.label(th.hint_text(format!("检测到的手柄接口：{labels}")))
                .on_hover_text("按系统公开的设备信息显示，同名合并。接收器也可能被列出，不代表当前震动目标。");
        }
    }

    /// 两版只显示原生震动总开关，连接方式由设备扫描自动选择。
    fn native_output_row(&self, ui: &mut egui::Ui, th: &Theme) {
        let mut enabled = self.backend.with_config(|c| c.native_haptics.enabled);
        let changed = ui.horizontal_wrapped(|ui| {
            let changed = ui.checkbox(&mut enabled, "原生手柄震动")
                .on_hover_text("PS5、NS Pro、Steam 自动识别有线和蓝牙，优先有线。此开关不影响 Xbox / XInput。")
                .changed();
            if enabled && let Some(name) = self.backend.native_output_name() {
                ui.label(th.hint_text(format!("已打开：{name}")));
            }
            changed
        }).inner;
        let err_id = ui.id().with("native-output-error");
        if changed {
            let result = self.backend.set_native_output_enabled(enabled);
            ui.data_mut(|d| match result {
                Ok(()) => d.remove::<String>(err_id),
                Err(err) => d.insert_temp(err_id, format!("未能保存，已恢复原设置：{err}")),
            });
            ui.ctx().request_repaint();
        }
        if let Some(error) = ui.data(|d| d.get_temp::<String>(err_id)) {
            ui.colored_label(th.warn, error);
        }
    }

    /// ① 状态头: 图标 + 称呼 + 状态点 + 总开关 + 快捷自检/校准。
    pub(super) fn audio_hero(
        &mut self,
        ui: &mut egui::Ui,
        th: &Theme,
        tele: &Option<AudioTelemetry>,
        status: u8,
        enabled: bool,
    ) -> bool {
        use crate::state::audio_state::{resolve_algorithm_mode, AUDIO_ALGO_D};
        /* ★2026-12-06: D 原版 Xbox 的屏蔽门槛来自预设，校准按钮在 D 下无意义 → 隐藏。 */
        let is_d = self.backend.with_config(|c| {
            resolve_algorithm_mode(
                c.audio_haptics.audio_algorithm_mode.as_deref(),
                c.audio_haptics.smart_enabled,
            ) == AUDIO_ALGO_D
        });
        let mut toggled = None;
        th.card(ui, None, |ui| {
            ui.horizontal(|ui| {
                // 图标片 (强调色柔底 + 矢量声波)
                let (r, _) = ui.allocate_exact_size(egui::vec2(44.0, 44.0), egui::Sense::hover());
                ui.painter().rect_filled(r, 12.0, th.accent_soft);
                widgets::Icon::SoundWave.paint(ui.painter(), r.shrink(11.0), th.accent);
                ui.add_space(SP_S);

                ui.vertical(|ui| {
                    ui.label(th.h2(if enabled { "音频震动已开启" } else { "音频震动已关闭" }));
                    ui.add_space(2.0);
                    ui.label(th.hint_text("独立开关：只影响音频震动，关掉它不会动到别的功能"));
                });

                // 右侧: 开关 (从右往左排, 先放开关 = 最右)
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let mut on = enabled;
                    if widgets::switch(ui, th, &mut on).changed() {
                        toggled = Some(on);
                    }
                    ui.add_space(SP_XS);
                    ui.label(th.hint_text(if enabled { "已开启" } else { "已关闭" }));
                });
            });

            self.pad_brand_line(ui, th);
            ui.add_space(SP_XS);
            self.native_output_row(ui, th);
            ui.add_space(SP_M);
            hairline(ui, th);
            ui.add_space(SP_S);

            /* 状态行: 呼吸点 + 状态 + 当前判定 + 快捷动作 */
            ui.horizontal(|ui| {
                let (dot, pulsing) = if !enabled {
                    (ui.visuals().weak_text_color(), false)
                } else {
                    match status {
                        AUDIO_STATUS_RUNNING => (th.good, true),
                        AUDIO_STATUS_WAIT_GAME | AUDIO_STATUS_WAIT_SOUND => (th.warn, false),
                        _ => (ui.visuals().weak_text_color(), false),
                    }
                };
                widgets::status_dot(ui, dot, pulsing, 4.5);
                let text = if !enabled {
                    "音频震动未开启".to_string()
                } else if status == AUDIO_STATUS_OFF {
                    // 开关刚打开、引擎还没接上声音: 说"已关闭"会和上方标题自相矛盾
                    "启动中（等引擎接上声音）".to_string()
                } else {
                    match tele.as_ref() {
                        Some(t) => format!(
                            "{} · {}",
                            audio_status_name(status),
                            if is_d { "XBOX 音频" } else { mapping::mode_name(t.mode) }
                        ),
                        None => audio_status_name(status).to_string(),
                    }
                };
                ui.label(egui::RichText::new(text).size(13.0).strong().color(th.heading));
                if enabled {
                    ui.label(th.hint_text("· 马达跟着声音实时输出"));
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if !is_d
                        && ui
                            .add(th.secondary_button("屏蔽校准 (3 秒)"))
                            .on_hover_text(
                                "点一下，然后保持当前环境安静 3 秒（别放游戏音效）。\n软件会自动测出背景噪音有多大，把屏蔽门槛调到刚好——换个新环境（新电脑/新耳机）时建议重新校准一次。",
                            )
                            .clicked()
                    {
                        self.backend
                            .dispatch(crate::ui_api::UiCommand::AudioCalibrate);
                    }
                    if ui
                        .add(th.secondary_button("马达自检 (0.5 秒)"))
                        .on_hover_text(
                            "不用放声音，直接让手柄震一下。\n震了 = 手柄那条线没问题；不震 = 检查手柄连接；震了但放声音时不震 = 检查上面的开关和声音设置。",
                        )
                        .clicked()
                    {
                        self.backend
                            .dispatch(crate::ui_api::UiCommand::AudioSelfCheck);
                    }
                });
            });
        });

        if let Some(on) = toggled {
            /* ★R2.14: 总开关 = 写 config + 立即落盘 + 两阶段热重载 (音频镜像在
             * reload_config 内) —— 与旧「save_to_file + reload_config」语义一致 */
            let _ = self
                .backend
                .update_config(crate::ui_api::Commit::Reload, |c| {
                    c.audio_haptics.enabled = on;
                });
            return true;
        }
        false
    }

    /// ② 校准建议条 (引擎给出建议门槛, 一键应用)。无建议时不出现在版面上。
    /// ★R2.14: 校准读数由帧首快照传入。
    pub(super) fn audio_calib_strip(&mut self, ui: &mut egui::Ui, th: &Theme, calib: u32) -> bool {
        use crate::state::audio_state::{resolve_algorithm_mode, AUDIO_ALGO_D};
        /* ★2026-12-06: D 原版 Xbox 的门槛由预设锁定，校准建议不适用 → 不显示。 */
        let is_d = self.backend.with_config(|c| {
            resolve_algorithm_mode(
                c.audio_haptics.audio_algorithm_mode.as_deref(),
                c.audio_haptics.smart_enabled,
            ) == AUDIO_ALGO_D
        });
        if calib == 0 || is_d {
            return false;
        }
        let mut applied = false;
        egui::Frame::NONE
            .fill(th.warn_soft)
            .stroke(egui::Stroke::new(1.0, th.warn.gamma_multiply(0.45)))
            .corner_radius(egui::CornerRadius::same(10))
            .inner_margin(egui::Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(ic::TARGET).size(15.0).color(th.warn));
                    ui.label(
                        egui::RichText::new(format!("校准完成：当前环境噪音已测出，屏蔽门槛建议设为 {calib}"))
                            .size(13.0)
                            .color(th.heading),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(th.secondary_button("忽略")).clicked() {
                            self.backend
                                .dispatch(crate::ui_api::UiCommand::AudioCalibDismiss);
                        }
                        if ui.add(th.primary_button("应用")).clicked() {
                            /* ★R2.14: 旧「写门槛 + 清校准 + 落盘」三步收敛到 backend */
                            match self.backend.audio_apply_calib() {
                                Ok(_) => applied = true,
                                Err(e) => self.audio_export_msg = Some(format!("应用校准失败：{e}")),
                            }
                        }
                    });
                });
            });
        ui.add_space(SP_M);
        applied
    }

    /// ④ 预设宫格: A 经典 6 档 / B·C 3 档 / D Xbox 7 档, 选中有描边 + 勾, 推荐档有星标。
    pub(super) fn audio_presets_card(
        &mut self,
        ui: &mut egui::Ui,
        th: &Theme,
        audio: &crate::config::AudioHapticsConfig,
    ) -> bool {
        let is_user = audio.presets.iter().any(|p| p.name == audio.preset);
        let mut current = if !is_user {
            mapping::xbox_preset_by_name(&audio.preset)
                .map(|p| p.name.to_string()).unwrap_or_else(|| audio.preset.clone())
        } else { audio.preset.clone() };
        /* ★R2.19c: 预设按当前震动模式分表 —— A 经典六档原样、B/C 智能三档精简。
         * 简版复用本卡片，所以两版自动一致，不需要在 gui/lite 里另画一份。 */
        let mode = crate::state::audio_state::resolve_algorithm_mode(
            audio.audio_algorithm_mode.as_deref(),
            audio.smart_enabled,
        );
        if !is_user && mode != crate::state::audio_state::AUDIO_ALGO_D {
            mapping::migrate_preset_label(&mut current, mode);
        }
        let presets = crate::audio_haptics::mapping::presets_for_mode(mode);
        let adjusted = crate::backend::BackendService::audio_builtin_preset_adjusted(audio);
        let retained = mode == crate::state::audio_state::AUDIO_ALGO_D
            && !is_user && mapping::xbox_preset_by_name(&audio.preset).is_some()
            && audio.d_profile_revision == 0;
        let current_label = if retained { format!("{current} · 保留旧调校") }
            else if adjusted { format!("{current} · 已调整") }
            else { current.clone() };
        let mut clicked: Option<&'static str> = None;

        th.card_with_actions(
            ui,
            Some("预设"),
            |ui| {
                th.badge(ui, &format!("当前：{current_label}"), th.accent_text, th.accent_soft);
            },
            |ui| {
                let rec_line = if mode == crate::state::audio_state::AUDIO_ALGO_D {
                    format!(
                        "推荐从「{}」开始。想换手感就选下面的档位，想微调就调整总力度和左右力度；切换模式会保留你的设置。",
                        presets[0].name
                    )
                } else {
                    format!(
                        "先点一个场景就能用。想按口味微调，到「手感调节」里拖滑条。实测推荐「{}」——打游戏、看剧情都合适。",
                        presets[0].name
                    )
                };
                ui.label(th.hint_text(rec_line));
                if retained {
                    ui.label(th.hint_text("已保留升级前的手感；点击下方预设才应用新版调校。"));
                }
                if mode == crate::state::audio_state::AUDIO_ALGO_D {
                    ui.label(th.hint_text("轻柔档可能不响应很轻、很短的声音；清晰档减轻持续反馈，不会识别或分离音乐。"));
                }
                ui.add_space(SP_M);

                let total = ui.available_width();
                let gap = SP_S;
                // A 经典 6 档 / B·C 3 档 / D 7 档: 宽屏一行 3 个, 窄屏 2 列; 描述一行放得下
                let cols = if total >= 640.0 {
                    3
                } else {
                    2
                }
                .min(presets.len());
                let tile_w = ((total - gap * (cols as f32 - 1.0)) / cols as f32).max(96.0);

                for start in (0..presets.len()).step_by(cols) {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for (i, p) in presets.iter().enumerate().skip(start).take(cols) {
                            let (scene, mut feel) = preset_copy(p.name);
                            if audio.separation_test.enabled(mode) {
                                feel = match p.name {
                                    "清晰音效" => "减轻对白震动，突出打击和技能音效",
                                    "全频强烈" | "全频强劲" => "全频反馈，同时减轻对白震动",
                                    _ => feel,
                                };
                            }
                            if preset_tile(
                                ui,
                                th,
                                p.name,
                                feel,
                                &format!("{scene} —— {feel}"),
                                i == 0,
                                !is_user && current == p.name,
                                tile_w,
                            )
                            .clicked()
                            {
                                clicked = Some(p.name);
                            }
                        }
                    });
                    if start + cols < presets.len() {
                        ui.add_space(gap);
                    }
                }
            },
        );

        match clicked {
            Some(name) => self.apply_audio_preset(name),
            None => false,
        }
    }

    /// ⑥ 实时监测: 频谱 + 双马达电平 + 三个统计 + 判定横幅。
    pub(super) fn audio_monitor_card(
        &mut self,
        ui: &mut egui::Ui,
        th: &Theme,
        tele: &Option<AudioTelemetry>,
        enabled: bool,
        audio: &crate::config::AudioHapticsConfig,
    ) {
        th.card(ui, Some("实时监测"), |ui| {
            if !enabled {
                // 空态做成一行, 不占版面 (原来整块空出 ~150px)
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::hover());
                    widgets::Icon::SoundWave.paint(ui.painter(), r, th.hint);
                    ui.add_space(SP_XS);
                    ui.label(
                        egui::RichText::new("音频震动已关闭")
                            .size(13.5)
                            .strong()
                            .color(th.heading),
                    );
                    ui.add_space(SP_XS);
                    ui.label(th.hint_text(
                        "打开上面的总开关，这里就会显示频谱、两条马达电平和当前判定。",
                    ));
                });
                return;
            }
            let Some(t) = tele else {
                ui.label(th.hint_text("（监测数据被引擎占用，本帧跳过）"));
                return;
            };

            /* ★2026-12-06: D 原版 Xbox 走独立 PCM→XboxChannel 路径，不产出 B 的
             * 频谱/判定；这里只显示左右马达实时电平，避免展示 0 值的假统计。 */
            if crate::state::audio_state::resolve_algorithm_mode(
                audio.audio_algorithm_mode.as_deref(),
                audio.smart_enabled,
            ) == crate::state::audio_state::AUDIO_ALGO_D
            {
                ui.label(th.hint_text(
                    "这里显示左右马达的实时力度。D 模式按左右声音响应，不显示其他模式的声音分类。",
                ));
                ui.add_space(SP_M);
                split_cols(ui, 2, SP_L, |ui, i| {
                    if i == 0 {
                        motor_bar(ui, th, "左马达 低频", t.level_l, th.motor_l);
                    } else {
                        motor_bar(ui, th, "右马达 高频", t.level_r, th.motor_r);
                    }
                });
                return;
            }

            draw_spectrum(ui, th, t);
            ui.add_space(SP_M);

            split_cols(ui, 2, SP_L, |ui, i| {
                if i == 0 {
                    motor_bar(ui, th, "左马达 低频", t.level_l, th.motor_l);
                } else {
                    motor_bar(ui, th, "右马达 高频", t.level_r, th.motor_r);
                }
            });

            ui.add_space(SP_M);
            hairline(ui, th);
            ui.add_space(SP_S);

            let map_max = audio.map_max.max(1) as f32;
            split_cols(ui, 3, SP_M, |ui, i| match i {
                0 => mini_stat(ui, th, "背景噪声", &format!("{:.0}%", t.noise_floor / map_max * 100.0), th.text_weak, "没声音时环境有多吵"),
                1 => mini_stat(ui, th, "屏蔽门槛", &format!("{:.0}%", t.threshold_eff / map_max * 100.0), th.accent_text, "比它小的声音一律不震"),
                _ => mini_stat(ui, th, "爆发度", &format!("{:.0}%", t.transient.clamp(0.0, 1.0) * 100.0), th.info, "越大越接近鼓点/重击"),
            });

            ui.add_space(SP_M);
            mode_banner(ui, th, t.mode);
        });
    }

    /// ⑦ 手感调节: 三组滑条, 组内双列。
    pub(super) fn audio_tuning_card(
        &mut self,
        ui: &mut egui::Ui,
        th: &Theme,
        audio: &crate::config::AudioHapticsConfig,
    ) -> bool {
        use crate::state::audio_state::{resolve_algorithm_mode, AUDIO_ALGO_D};
        let mut dirty = false;
        let mode = resolve_algorithm_mode(
            audio.audio_algorithm_mode.as_deref(),
            audio.smart_enabled,
        );
        let is_d = mode == AUDIO_ALGO_D;
        th.card_with_actions(
            ui,
            Some("手感调节"),
            |ui| {
                th.badge(ui, "拖动即时生效", th.good, th.good_soft);
            },
            |ui| {
                /* ★2026-12-06: D 原版 Xbox 的算法参数全部来自预设，只有三个输出倍率
                 * 允许微调；其它滑条在 D 下无效（还会破坏预设指纹），直接不显示。 */
                if is_d {
                    ui.label(th.hint_text(
                        "这里调整总力度和左右力度，不会改变选中预设的手感类型。\n\
                         切换到其他模式再回来，会恢复这次的选择和微调。",
                    ));
                    group_head(ui, th, "力度");
                    split_cols(ui, 2, SP_L, |ui, i| {
                        if i == 0 {
                            dirty |= audio_slider!(self, ui, th, audio, master_gain_pct, 0..=150u32, 1.0, "%",
                                ic::SPEAKER_HIGH, "全局总强度",
                                "调大整体更猛，调小更温柔 · 默认 100",
                                "D 模式下它只是所有震动的总输出倍率，不改 Xbox 算法参数。默认 100%；觉得整体太猛就往下调，觉得没劲就往上调。"
                            );
                        }
                    });

                    group_head(ui, th, "双马达输出倍率");
                    split_cols(ui, 2, SP_L, |ui, i| {
                        if i == 0 {
                            dirty |= audio_slider!(self, ui, th, audio, low_gain_pct, 0..=200u32, 5.0, "%",
                                ic::WAVE_TRIANGLE, "低频量感（左马达）",
                                "左马达输出倍率 · 调 0 = 左马达不震",
                                "D 模式下只缩放左马达的最终输出，不改变原版算法的左/右分配。调 0 = 左马达不震。"
                            );
                        } else {
                            dirty |= audio_slider!(self, ui, th, audio, high_gain_pct, 0..=200u32, 5.0, "%",
                                ic::WAVE_SINE, "高频量感（右马达）",
                                "右马达输出倍率 · 调 0 = 右马达不震",
                                "D 模式下只缩放右马达的最终输出，不改变原版算法的左/右分配。调 0 = 右马达不震。"
                            );
                        }
                    });
                    return;
                }
                ui.label(th.hint_text("不确定就先用上面的预设，这里不用动。鼠标悬停在名称上能看到完整说明。"));

                group_head(ui, th, "力度与对比");
                split_cols(ui, 2, SP_L, |ui, i| {
                    if i == 0 {
                        dirty |= audio_slider!(self, ui, th, audio, master_gain_pct, 0..=150u32, 1.0, "%",
                            ic::SPEAKER_HIGH, "全局总强度",
                            "调大整体更猛，调小更温柔 · 建议 60-80",
                            "所有震动一起变大/变小。建议 60-80；觉得整体太猛就往下调，觉得没劲就往上调。"
                        );
                    } else {
                        dirty |= audio_slider!(self, ui, th, audio, punch_pct, 0..=200u32, 5.0, "%",
                            ic::LIGHTNING, "打击对比度",
                            "调大只有重击才猛震；调小每一下都有反馈",
                            "100% 是标准手感，不是音量。调大 → 轻攻击变轻、只有大招和重击才猛震；调小 → 每一下攻击都有明显反馈。"
                        );
                    }
                });

                group_head(ui, th, "双马达分频");
                split_cols(ui, 2, SP_L, |ui, i| {
                    if i == 0 {
                        dirty |= audio_slider!(self, ui, th, audio, low_gain_pct, 0..=200u32, 5.0, "%",
                            ic::WAVE_TRIANGLE, "低频量感（左马达）",
                            "爆炸、重击、贝斯的「轰」感 · 调 0 = 左马达不震",
                            "爆炸、重击、贝斯这种“轰”的感觉。调 0 = 左马达基本不震。"
                        );
                    } else {
                        dirty |= audio_slider!(self, ui, th, audio, high_gain_pct, 0..=200u32, 5.0, "%",
                            ic::WAVE_SINE, "高频量感（右马达）",
                            "枪声、打击、碎裂的「脆」感 · 调 0 = 右马达不震",
                            "枪声、打击、碎裂声这种“脆”的感觉。调 0 = 右马达基本不震。"
                        );
                    }
                });
                split_cols(ui, 2, SP_L, |ui, i| {
                    if i == 0 {
                        dirty |= audio_slider!(self, ui, th, audio, rhythm_pct, 0..=100u32, 5.0, "%",
                            ic::METRONOME, "节奏力度（跟鼓点）",
                            "听歌/挂机时跟鼓点震 · 0 = 完全不跟鼓点",
                            "听歌/挂机时跟着鼓点震的强度。0 = 听歌完全不跟鼓点；听歌想要节奏感就调到 40-70。"
                        );
                    }
                });

                group_head(ui, th, "动态与门槛");
                split_cols(ui, 2, SP_L, |ui, i| {
                    if i == 0 {
                        dirty |= audio_slider!(self, ui, th, audio, mask_threshold, 0..=1200u32, 20.0, "",
                            ic::SHIELD, "背景屏蔽门槛",
                            "调高更安静，调低更灵敏 · 默认 400 · 不确定就用上方「屏蔽校准」",
                            "比这个响度小的声音一律不震。调高 = 更安静（音乐、杂音更不容易震到手）；调低 = 更灵敏。\n默认 400 适合大多数游戏；听歌挂机嫌吵就加到 600-800；嫌震得迟钝就减到 200-300。\n不确定就点上面的「屏蔽校准」，让软件自动测。"
                        );
                    } else {
                        dirty |= audio_slider!(self, ui, th, audio, attack_pct, 5..=90u32, 1.0, "%",
                            ic::GAUGE, "响应速度",
                            "调高声一响立刻震、更跟手 · 打游戏建议 60 以上",
                            "调高 = 声一响手立刻震，更跟手；调低 = 更柔和。打游戏建议 60 以上。"
                        );
                    }
                });
                split_cols(ui, 2, SP_L, |ui, i| {
                    if i == 0 {
                        dirty |= audio_slider!(self, ui, th, audio, release_pct, 2..=60u32, 1.0, "%",
                            ic::WIND, "余韵",
                            "调高拖尾更绵长，调低干脆利落",
                            "声音停下后震动收尾多快。调高 = 拖尾长、更绵；调低 = 干脆利落。"
                        );
                    }
                });
            },
        );
        dirty
    }

    /// ⑧ 屏蔽选项: 三个自动开关 + 两条压制滑条 (双列, 左开关右滑条)。
    pub(super) fn audio_mask_card(
        &mut self,
        ui: &mut egui::Ui,
        th: &Theme,
        audio: &crate::config::AudioHapticsConfig,
    ) -> bool {
        use crate::state::audio_state::{resolve_algorithm_mode, AUDIO_ALGO_D};
        /* ★2026-12-06: D 原版 Xbox 的屏蔽/分类参数由预设锁定，这组通用开关在 D 下
         * 不参与算法；整卡隐藏，避免"拖了没反应"并防止改动预设指纹。 */
        if resolve_algorithm_mode(
            audio.audio_algorithm_mode.as_deref(),
            audio.smart_enabled,
        ) == AUDIO_ALGO_D
        {
            return false;
        }
        let mut dirty = false;
        th.card(ui, Some("屏蔽选项"), |ui| {
            ui.label(th.hint_text("防 BGM 和杂音乱震。三个开关都建议开着，剩下两条滑条按口味调。"));
            ui.add_space(SP_M);
            split_cols(ui, 2, SP_L, |ui, i| {
                if i == 0 {
                    dirty |= audio_check!(self, ui, th, audio, auto_profile,
                        "智能识别（自动分辨游戏 / 音乐 / 安静）",
                        "放 BGM 时压住连续震动，只留鼓点和真音效",
                        "推荐开着。软件会自动判断现在放的是游戏音效还是背景音乐：\n放 BGM 时压住连续震动只留鼓点和真音效，安静时手柄完全不动。\n嫌它误判就关掉，关掉后完全按下面的滑条来。"
                    );
                    ui.add_space(SP_S);
                    dirty |= audio_check!(self, ui, th, audio, adaptive_threshold,
                        "自动屏蔽背景噪音",
                        "背景越吵，门槛自动抬得越高",
                        "推荐开着。软件会一直听着背景噪音有多大，自动把门槛抬高到噪音之上。\n背景越吵门槛越高，BGM 和环境音就不容易震到手。"
                    );
                    ui.add_space(SP_S);
                    dirty |= audio_check!(self, ui, th, audio, quiet_mask,
                        "安静时手柄完全不动",
                        "挂机 / 读图 / 大厅安静时保持零震动",
                        "推荐开着。没有游戏音效时（挂机/读图/大厅安静下来）手柄保持零震动。\n关掉 = 安静时也保留一半的轻微跟随。"
                    );
                } else {
                    dirty |= audio_slider!(self, ui, th, audio, music_mask_pct, 0..=100u32, 5.0, "%",
                        ic::MUSIC_NOTES, "音乐段压制强度",
                        "识别到 BGM 时额外压掉多少震动",
                        "识别到背景音乐时，连续震动额外压掉多少。默认 60%；\n嫌听歌时手还是一直震就调到 80-100；嫌压制太狠（BGM 里的大招不震了）就调低。"
                    );
                    ui.add_space(SP_XS);
                    dirty |= audio_slider!(self, ui, th, audio, texture_pct, 0..=100u32, 5.0, "%",
                        ic::SPARKLE, "细腻麻感",
                        "听人声 / ASMR 的微颤质感 · 打游戏建议 0-30",
                        "听人声/ASMR/轻声内容时的微弱麻颤质感。不打游戏只听声音的话可以调高一点；打游戏建议 0-30。"
                    );
                }
            });
        });
        dirty
    }

    /// ③ 听哪些声音 (音频专属白名单): 决定这个功能对谁生效 —— 开关在卡头, 命中情况右侧实时反馈。
    fn audio_whitelist_card(
        &mut self,
        ui: &mut egui::Ui,
        th: &Theme,
        audio: &crate::config::AudioHapticsConfig,
        tele: &Option<AudioTelemetry>,
    ) -> bool {
        let mut dirty = false;
        let on = audio.whitelist_enabled;
        let mut toggle: Option<bool> = None;

        th.card_with_actions(
            ui,
            Some("听哪些声音"),
            |ui| {
                /* ★R2.16c: 卡头不再放含义模糊的开关。
                 * 旧版一个开关 + "听整个电脑/只听名单里的"两句话, 用户分不清
                 * 开到底是听白名单还是听全部。改成正文里两个明确选项。 */
                ui.label(th.hint_text(if on { "当前：只听白名单" } else { "当前：听整个电脑" }));
            },
            |ui| {
                /* ★R2.16c 二选一: 明确写出两个选项本身, 而不是让用户猜开关的含义。
                 * 默认（首次运行）= 只听白名单。名单为空时引擎自动不过滤, 不会静音。 */
                ui.horizontal(|ui| {
                    if ui
                        .selectable_label(on, egui::RichText::new("只听白名单").size(13.0).strong())
                        .on_hover_text("推荐：只有当白名单里的游戏在前台时才读它的声音，QQ 音乐/网页视频/语音一律不理。名单为空时自动不过滤。")
                        .clicked()
                        && !on
                    {
                        toggle = Some(true);
                    }
                    ui.add_space(SP_S);
                    if ui
                        .selectable_label(!on, egui::RichText::new("听整个电脑").size(13.0).strong())
                        .on_hover_text("任何程序在放声音都读：游戏 + 音乐 + 视频 + 语音通话。适合只有一个游戏、懒得填名单的情况。")
                        .clicked()
                        && on
                    {
                        toggle = Some(false);
                    }
                });
                ui.add_space(SP_S);
                ui.label(th.hint_text(if on {
                    "只听白名单里的游戏；名单是空的就先听整个电脑，不会没声音。"
                } else {
                    "现在听整个电脑的声音（音乐、视频、语音全算）。想只对游戏生效，点上面的「只听白名单」。"
                }));

                // ★R2.16b: 选了"听整个电脑"时细节全部收起
                if on {
                    // 条目来源: 默认复用连发白名单 (玩家只维护一份)
                    let src_macro = !audio.whitelist_source.eq_ignore_ascii_case("custom");
                    ui.add_space(SP_M);
                    ui.horizontal(|ui| {
                        ui.label(th.hint_text("名单用"));
                        if ui
                            .selectable_label(src_macro, egui::RichText::new("连发白名单那份").size(12.5))
                            .on_hover_text("与「连发映射」页的白名单共用同一份列表（只读，不会改它）。推荐。")
                            .clicked()
                            && !src_macro
                        {
                            self.backend
                                .update_audio_config(|a| a.whitelist_source = "macro".to_string());
                            dirty = true;
                        }
                        if ui
                            .selectable_label(!src_macro, egui::RichText::new("单独填一份").size(12.5))
                            .on_hover_text("音频震动单独一份名单，和连发白名单互不影响。")
                            .clicked()
                            && src_macro
                        {
                            self.backend
                                .update_audio_config(|a| a.whitelist_source = "custom".to_string());
                            dirty = true;
                        }

                        // 右侧: 命中判定 (开名单后"到底有没有生效"一眼可见)
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            match (on, tele.as_ref()) {
                                (false, _) => {
                                    th.badge(ui, "未启用 · 全局听", th.text_weak, th.card_alt);
                                }
                                (true, Some(t)) if t.wl_matched => {
                                    th.badge(ui, "命中 · 正在读这个游戏", th.good, th.good_soft);
                                }
                                (true, Some(t)) if t.wl_entries == 0 => {
                                    th.badge(ui, "暂未过滤", th.hint, th.card_alt);
                                }
                                (true, Some(_)) => {
                                    th.badge(ui, "拦截中 · 前台不在名单", th.warn, th.warn_soft);
                                }
                                (true, None) => {}
                            }
                        });
                    });

                    // 单独填一份时才给输入框; 复用连发那份就不用重复维护
                    if !src_macro {
                        ui.add_space(SP_S);
                        let r = th.text_input(
                            ui,
                            &mut self.audio_whitelist_edit,
                            "DNF.exe, E:\\Games\\DFO.exe（逗号分隔，可填完整路径）",
                            ui.available_width().max(160.0),
                            egui::Id::new("audio_whitelist_input"),
                        );
                        if r.changed() {
                            /* ★R2.14: 编辑框缓冲留在 GUI, 条目整表替换走 backend */
                            let entries: Vec<String> = self
                                .audio_whitelist_edit
                                .split([',', '\n'])
                                .map(|s| s.trim().to_string())
                                .filter(|s| !s.is_empty())
                                .collect();
                            let _ = self.backend.audio_whitelist_set(entries);
                            dirty = true;
                        }
                    }

                    // 细节行: 来源 / 条目 / 前台 (只有开了名单才有意义)
                    if on {
                        if let Some(t) = tele {
                            ui.add_space(SP_S);
                            ui.label(th.hint_text(format!(
                                "来源 {} · 条目 {} · 前台 {}",
                                if t.wl_source.is_empty() { "-" } else { &t.wl_source },
                                t.wl_entries,
                                if t.wl_foreground.is_empty() {
                                    "(未取到)"
                                } else {
                                    &t.wl_foreground
                                },
                            )));
                            // 下一步该干什么, 直接说, 别让玩家自己猜
                            if t.wl_entries == 0 {
                                ui.label(
                                    egui::RichText::new(
                                        "名单还是空的，现在先听整个电脑（不会没声音）。想只对游戏生效：去左边「白名单修改」加一个游戏，或切到「单独填一份」。",
                                    )
                                    .color(th.hint)
                                    .size(11.5),
                                );
                            } else if !t.wl_matched {
                                ui.label(th.hint_text("把游戏切到前台，这里就会变成「命中」。"));
                            }
                            if !t.wl_error.is_empty() {
                                ui.label(
                                    egui::RichText::new(format!("进程信息获取提示：{}", t.wl_error))
                                        .color(th.warn)
                                        .size(11.5),
                                );
                            }
                            if t.wl_degraded {
                                ui.label(
                                    egui::RichText::new(
                                        "按进程精确监听不可用，已降级为听整个设备（仍按前台判断）。\n游戏以管理员运行时，请也以管理员身份启动本工具。",
                                    )
                                    .color(th.warn)
                                    .size(11.5),
                                );
                            }
                        }
                    }

                    // 监听方式属于排障项, 收起, 不占版面
                    ui.add_space(SP_S);
                    egui::CollapsingHeader::new(
                        egui::RichText::new("监听方式（默认就够用）")
                            .size(12.0)
                            .color(th.text_weak),
                    )
                    .id_salt("audio_wl_advanced")
                    .show(ui, |ui| {
                        ui.add_space(SP_XS);
                        /* ★R2.21 采集输出设备: 默认 = 系统当前默认输出设备;
                         * 手动选中某台后, 全设备环回固定抓那台, 不受系统默认设备切换影响。 */
                        let chosen = self.audio_devices.choose(ui, &audio.capture_device_id);
                        ui.label(
                            egui::RichText::new(
                                "默认跟随系统默认输出设备；抓不到声音时在这里手动指定那台设备（仅全设备环回生效）",
                            )
                            .size(11.0)
                            .color(th.text_weak),
                        );
                        if let Some(id) = chosen {
                            self.backend
                                .update_audio_config(|a| a.capture_device_id = id);
                            dirty = true;
                        }
                        ui.add_space(SP_XS);
                        let mut process_mode = audio.whitelist_mode.eq_ignore_ascii_case("process");
                        if ui
                            .checkbox(&mut process_mode, "只监听名单进程的声音（Win10 2004+）")
                            .on_hover_text(
                                "开 = 只收名单里那个游戏的声音，别的程序的声音根本不进采集。\n关 = 只要前台在名单里就听整个设备的声音（兼容旧系统）。",
                            )
                            .changed()
                        {
                            self.backend.update_audio_config(|a| {
                                a.whitelist_mode = if process_mode {
                                    "process".to_string()
                                } else {
                                    "foreground".to_string()
                                };
                            });
                            dirty = true;
                        }
                        if process_mode {
                            ui.label(th.hint_text("监听游戏及其子进程"));
                        }
                    });
                }
            },
        );

        if let Some(v) = toggle {
            self.backend.update_audio_config(|a| {
                a.whitelist_enabled = v;
                // 老字段只作遗留别名, 不再驱动行为
                a.whitelist_filter = false;
            });
            dirty = true;
        }
        dirty
    }

    /// ⑨ 高级选项 (默认折叠, 默认值即最佳)。
    pub(super) fn audio_advanced_card(
        &mut self,
        ui: &mut egui::Ui,
        th: &Theme,
        audio: &crate::config::AudioHapticsConfig,
    ) -> bool {
        use crate::state::audio_state::{resolve_algorithm_mode, AUDIO_ALGO_D};
        /* ★2026-12-06: D 原版 Xbox 的双马达/频带/响度标尺全部来自预设，
         * 这里的通用高级项在 D 下无效且会改预设指纹 → 整卡隐藏。 */
        if resolve_algorithm_mode(
            audio.audio_algorithm_mode.as_deref(),
            audio.smart_enabled,
        ) == AUDIO_ALGO_D
        {
            return false;
        }
        let mut dirty = false;
        th.card(ui, None, |ui| {
            egui::CollapsingHeader::new(
                egui::RichText::new("高级选项（默认值就够用，不建议乱调）").size(13.0).color(th.text_weak),
            )
            .id_salt("audio_advanced")
            .show(ui, |ui| {
                ui.add_space(SP_S);
                th.panel(ui, Some("马达与频带"), |ui| {
                    dirty |= audio_check!(self, ui, th, audio, dual_motor,
                        "双马达分频（低频走左、高频走右）",
                        "左马达管「轰」，右马达管「脆」，层次更分明",
                        "推荐开。左马达管“轰”（爆炸/贝斯），右马达管“脆”（枪声/打击），层次更分明。\n关掉 = 两颗马达一起同步震，感觉更“整”，但少了层次。"
                    );
                    ui.add_space(SP_XS);
                    dirty |= audio_check!(self, ui, th, audio, vocal_only,
                        "只跟人声频段（双马达关闭时生效）",
                        "只跟人声能量，音乐/环境音基本不震 · 适合看剧听书",
                        "开了以后只跟人声频段的能量，音乐/环境音基本不震。适合看剧/听书。"
                    );
                    ui.add_space(SP_S);
                    split_cols(ui, 2, SP_L, |ui, i| match i {
                        0 => dirty |= audio_slider!(self, ui, th, audio, bass_high_hz, 200..=1000u32, 10.0, " Hz",
                            ic::WAVE_TRIANGLE, "低频上限",
                            "低于这个频率算「低频」走左马达 · 默认 750",
                            "低于这个频率的声音算“低频”走左马达。默认 750；觉得低频抢戏就调低，觉得轰得不够就调高。"
                        ),
                        1 => dirty |= audio_slider!(self, ui, th, audio, vocal_low_hz, 300..=1500u32, 10.0, " Hz",
                            ic::MICROPHONE, "人声下限",
                            "人声频段的下边界 · 默认 600，一般不用动",
                            "人声频段的下边界，默认 600。一般不用动。"
                        ),
                        _ => {}
                    });
                    split_cols(ui, 2, SP_L, |ui, i| {
                        if i == 0 {
                            dirty |= audio_slider!(self, ui, th, audio, vocal_high_hz, 1500..=8000u32, 50.0, " Hz",
                                ic::MICROPHONE, "人声上限",
                                "人声频段的上边界 · 默认 4200，一般不用动",
                                "人声频段的上边界，默认 4200。一般不用动。"
                            );
                        }
                    });
                });

                ui.add_space(SP_S);
                th.panel(ui, Some("响度标尺"), |ui| {
                    split_cols(ui, 2, SP_L, |ui, i| match i {
                        0 => dirty |= audio_slider!(self, ui, th, audio, map_max, 1000..=12000u32, 100.0, "",
                            ic::GAUGE, "满格响度",
                            "多响算震满格 · 默认 6000 · 门槛决定震不震，这条决定震多满",
                            "声音响到什么程度算“震满格”。默认 6000；觉得动静大了调高，觉得不够劲调低。\n（配合「背景屏蔽门槛」用：门槛决定“震不震”，这条决定“震多满”。）"
                        ),
                        1 => dirty |= audio_slider!(self, ui, th, audio, dead_zone_pct, 0..=20u32, 1.0, "%",
                            ic::ARROW_COUNTER_CLOCKWISE, "震动死区",
                            "低于这个强度直接归零，消除马达底噪 · 默认 4",
                            "低于这个强度的输出直接归零，消除马达细微的“嗡嗡”底噪。默认 4；嫌轻微动静太黏就加到 6-8。"
                        ),
                        _ => {}
                    });
                });
            });
        });
        dirty
    }

    /// ⑩ 说明 (预期管理: 六条, 双列排布)。
    fn audio_notes_card(&mut self, ui: &mut egui::Ui, th: &Theme) {
        const NOTES: [&str; 6] = [
            "本引擎是纯算法（频带分析 / Xbox 原版包络），不需要下载任何模型文件。",
            "Xbox 手柄只有 2 颗马达（低频 + 高频），震动层次受马达物理限制，不是软件问题。",
            "与 DLL 震动同时开启时两者取最大值合并（互不覆盖）；DNF 内建议只用 DLL 模式（受击更精准），音频模式适合免注入场景与其他游戏。",
            "马达保护：持续高输出 10 秒自动限幅 60% 持续 5 秒（防马达过热）。",
            "换了耳机/音箱/环境之后，建议重新点一次「屏蔽校准」（D 原版 Xbox 模式除外：该模式使用预设参数）。",
            "白名单条目默认直接复用连发白名单；关掉音频震动时，连发/组合键/DLL 注入行为与旧版完全一致。",
        ];
        th.card(ui, Some("说明"), |ui| {
            split_cols(ui, 2, SP_L, |ui, i| {
                let range = if i == 0 { 0..3 } else { 3..6 };
                for n in range {
                    ui.horizontal_top(|ui| {
                        let (r, _) = ui.allocate_exact_size(egui::vec2(14.0, 15.0), egui::Sense::hover());
                        ui.painter().circle_filled(r.center() + egui::vec2(0.0, 1.0), 2.0, th.accent.gamma_multiply(0.75));
                        ui.add(
                            egui::Label::new(egui::RichText::new(NOTES[n]).size(11.5).color(th.hint))
                                .wrap(),
                        );
                    });
                    ui.add_space(SP_XS);
                }
            });
        });
    }

    /// ⑤ 我的预设 + 备份分享 (紧跟预设宫格, 归为"预设管理")。
    /// 拆成独立卡片, 避免宫格卡片过高。
    pub(super) fn audio_user_presets_card(
        &mut self,
        ui: &mut egui::Ui,
        th: &Theme,
        audio: &crate::config::AudioHapticsConfig,
    ) -> bool {
        let mut dirty = false;
        let mut to_apply: Option<usize> = None;
        let mut to_delete: Option<usize> = None;
        let mut to_select: Option<usize> = None;
        let current = audio.preset.clone();
        let sel = self.audio_user_sel;

        th.card(ui, Some("我的预设"), |ui| {
            if audio.presets.is_empty() {
                ui.label(th.hint_text(
                    "还没有自定义预设。在「手感调节」里调好后，在这一行起个名字保存 —— 以后一键切回来。",
                ));
            } else {
                for (i, e) in audio.presets.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let is_cur = e.name == current;
                        if ui
                            .selectable_label(i == sel, egui::RichText::new(&e.name).size(13.0))
                            .clicked()
                        {
                            to_select = Some(i);
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add(th.secondary_button("删除")).clicked() {
                                to_delete = Some(i);
                            }
                            if ui.add(th.secondary_button("应用")).clicked() {
                                to_apply = Some(i);
                            }
                            if is_cur {
                                th.badge(ui, "使用中", th.good, th.good_soft);
                            }
                        });
                    });
                }
            }

            ui.add_space(SP_M);
            hairline(ui, th);
            ui.add_space(SP_S);

            ui.horizontal(|ui| {
                ui.label(th.weak("保存当前设置为"));
                th.text_input(
                    ui,
                    &mut self.audio_preset_name,
                    "给这份设置起个名字",
                    180.0,
                    egui::Id::new("audio_preset_name_input"),
                );
                let name = self.audio_preset_name.trim().to_string();
                let name_ok = !name.is_empty() && !self.backend.audio_preset_protected(&name);
                let btn = if name_ok {
                    th.primary_button("保存")
                } else {
                    th.secondary_button("保存")
                };
                if ui
                    .add_enabled(name_ok, btn)
                    .on_hover_text(if name_ok {
                        "把当前所有滑条的值存成一个预设（同名直接覆盖）"
                    } else if name.is_empty() {
                        "先起个名字"
                    } else {
                        "这个名字和内置预设重名了，换一个（内置预设永远可用，不能被覆盖）"
                    })
                    .clicked()
                {
                    /* ★R2.14: 当前参数快照 → 同名覆盖 upsert, 单次 backend 调用 */
                    let _ = self.backend.save_audio_preset(&name);
                    self.audio_preset_name.clear();
                    self.audio_export_msg = Some(format!("已保存预设「{name}」"));
                    dirty = true;
                }
                if !name_ok && !self.audio_preset_name.trim().is_empty() {
                    ui.label(
                        egui::RichText::new("与内置预设重名")
                            .size(11.5)
                            .color(th.warn),
                    );
                }
            });
        });

        if let Some(i) = to_select {
            self.audio_user_sel = i;
        }
        if let Some(i) = to_apply {
            if let Some(e) = audio.presets.get(i).cloned() {
                self.apply_preset_entry(&e);
                self.audio_user_sel = i;
                dirty = true;
            }
        }
        if let Some(i) = to_delete {
            if i < audio.presets.len() {
                let _ = self.backend.delete_audio_preset(i);
                self.audio_user_sel = 0;
                dirty = true;
            }
        }
        dirty
    }

    /// ⑪ 备份与分享: 导出 / 导入 / 还原默认。
    pub(super) fn audio_backup_card(
        &mut self,
        ui: &mut egui::Ui,
        th: &Theme,
        audio: &crate::config::AudioHapticsConfig,
    ) -> bool {
        let mut dirty = false;
        th.card(ui, Some("备份与分享"), |ui| {
            ui.label(th.hint_text("导出的 .toml 存在程序目录，可以发给别人或换电脑用。"));
            ui.add_space(SP_M);

            ui.horizontal(|ui| {
                if ui
                    .add(th.secondary_button("导出当前设置"))
                    .on_hover_text("把当前所有音频震动参数导出成一个 .toml 文件（存在程序目录），可以发给别人或换电脑用")
                    .clicked()
                {
                    let entry = Self::snapshot_config_entry(audio, &audio.preset);
                    match toml::to_string_pretty(&entry) {
                        Ok(body) => {
                            let content = format!(
                                "# ═══════════════════════════════════════════════════════\n\
                                 #  Sorahk 音频震动设定导出 (v{APP_VERSION})\n\
                                 #  导入: 音频震动页 → 我的预设 → 导入\n\
                                 # ═══════════════════════════════════════════════════════\n{body}"
                            );
                            let fname = Self::save_export_file(&content, "audio_export");
                            self.audio_export_msg = Some(format!("已导出：{fname}（程序目录）"));
                        }
                        Err(e) => self.audio_export_msg = Some(format!("导出失败：{e}")),
                    }
                }

                let files = crate::job_presets::list_export_files_for_route("audio_export", false);
                if !files.is_empty() {
                    let sel = self.audio_import_sel.min(files.len() - 1);
                    egui::ComboBox::from_id_salt("audio_import_sel")
                        .selected_text(egui::RichText::new(&files[sel]).size(12.5))
                        .width(190.0)
                        .show_ui(ui, |ui| {
                            for (i, f) in files.iter().enumerate() {
                                if ui.selectable_label(i == sel, f).clicked() {
                                    self.audio_import_sel = i;
                                }
                            }
                        });
                    if ui
                        .add(th.secondary_button("导入"))
                        .on_hover_text("从导出文件读取预设并应用（名字与内置重名的会被拒绝）")
                        .clicked()
                    {
                        let f = &files[sel];
                        match std::fs::read_to_string(format!("{f}"))
                            .ok()
                            .and_then(|s| toml::from_str::<crate::config::AudioPresetConfig>(&s).ok())
                        {
                            Some(mut e)
                                if !e.name.trim().is_empty()
                                    && !self.backend.audio_preset_protected(e.name.trim()) =>
                            {
                                e.name = e.name.trim().to_string();
                                let name = e.name.clone();
                                /* ★R2.14: 自定义预设表 upsert 走 backend (立即落盘) */
                                let upsert = e.clone();
                                let _ = self
                                    .backend
                                    .update_config(crate::ui_api::Commit::Save, |c| {
                                        match c
                                            .audio_haptics
                                            .presets
                                            .iter()
                                            .position(|x| x.name == name)
                                        {
                                            Some(pos) => c.audio_haptics.presets[pos] = upsert,
                                            None => c.audio_haptics.presets.push(upsert),
                                        }
                                    });
                                self.apply_preset_entry(&e);
                                dirty = true;
                                self.audio_export_msg = Some(format!("已导入并应用：{name}（{f}）"));
                            }
                            Some(e) if self.backend.audio_preset_protected(e.name.trim()) => {
                                self.audio_export_msg = Some(format!(
                                    "导入失败：「{}」与内置预设重名，请改名字后重新导出",
                                    e.name.trim()
                                ));
                            }
                            _ => {
                                self.audio_export_msg =
                                    Some(format!("{f} 解析失败（文件损坏或不是音频震动导出）"));
                            }
                        }
                    }
                }
            });

            ui.add_space(SP_M);
            hairline(ui, th);
            ui.add_space(SP_S);

            let recommended = self.recommended_preset_name();
            ui.horizontal(|ui| {
                if ui
                    .add(th.secondary_button("还原默认"))
                    .on_hover_text(format!(
                        "清空我的全部自定义预设，并回到推荐档「{recommended}」"
                    ))
                    .clicked()
                {
                    let _ = self
                        .backend
                        .update_config(crate::ui_api::Commit::Save, |c| {
                            c.audio_haptics.presets.clear();
                        });
                    self.audio_user_sel = 0;
                    self.audio_apply_first_preset();
                    self.audio_export_msg =
                        Some(format!("已清空自定义预设，回到「{recommended}」"));
                    dirty = true;
                }
                ui.label(th.hint_text("会清空「我的预设」，引擎参数回到推荐档"));
            });

            if let Some(m) = &self.audio_export_msg {
                ui.add_space(SP_S);
                let bad = m.contains("失败");
                ui.label(
                    egui::RichText::new(m)
                        .size(11.5)
                        .color(if bad { th.bad } else { th.good }),
                );
            }
        });
        dirty
    }

    /// 当前震动模式的推荐档名：A 经典 = 「音效清晰」，B/C = 「清晰音效」，D = 「Xbox 均衡」。
    fn recommended_preset_name(&self) -> &'static str {
        self.backend.with_config(|c| {
            let a = &c.audio_haptics;
            let mode = crate::state::audio_state::resolve_algorithm_mode(
                a.audio_algorithm_mode.as_deref(),
                a.smart_enabled,
            );
            crate::audio_haptics::mapping::presets_for_mode(mode)[0].name
        })
    }

    /// 还原默认: 应用当前模式的第一档内置预设 (推荐档), 避免借用冲突单独抽出。
    fn audio_apply_first_preset(&mut self) {
        let name = self.recommended_preset_name();
        self.apply_audio_preset(name);
    }
}


/* ═══════════════════════════ 版式小工具 (本页专用) ═══════════════════════════ */

/// 把当前行等宽切成 n 列, 逐列回调 (窄屏自动变窄, 由调用方决定是否回落单列)。
///
/// ⚠ 列内必须用 `ui.vertical` 起子 Ui: `Frame::show` 会继承父 Ui 的布局, 直接把卡片
/// 塞进 `horizontal_top` 会让卡片内容也横向排 (标题和正文挤成一行、卡片撑满整行)。
fn split_cols(ui: &mut egui::Ui, n: usize, gap: f32, mut add: impl FnMut(&mut egui::Ui, usize)) {
    let total = ui.available_width();
    let n_f = n as f32;
    let w = ((total - gap * (n_f - 1.0)) / n_f).max(120.0);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for i in 0..n {
            if i > 0 {
                ui.add_space(gap);
            }
            ui.vertical(|ui| {
                ui.set_width(w);
                ui.spacing_mut().item_spacing.x = SP_S;
                add(ui, i);
            });
        }
    });
}

/// 1px 分隔线 (占满当前宽度, 上下各留 1px 视觉呼吸)。
fn hairline(ui: &mut egui::Ui, th: &Theme) {
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), 1.0),
        egui::Sense::hover(),
    );
    ui.painter()
        .hline(rect.x_range(), rect.center().y, egui::Stroke::new(1.0, th.stroke));
}

/// 组内小标题 + 右侧延伸细线 (分组感靠这条线, 不靠色块)。
fn group_head(ui: &mut egui::Ui, th: &Theme, text: &str) {
    ui.add_space(SP_M);
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(text)
                .size(12.0)
                .strong()
                .family(Theme::font_bold())
                .color(th.text_weak),
        );
        let rest = ui.available_width();
        if rest > 8.0 {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(rest, 1.0), egui::Sense::hover());
            ui.painter()
                .hline(rect.x_range(), rect.center().y, egui::Stroke::new(1.0, th.stroke));
        }
    });
    ui.add_space(SP_S);
}

/// 滑条行: 图标 + 名称 + 右对齐数值 / 满宽滑轨 / 一句人话。
///
/// ★R2.18 `pub(super)`: 简版 (`gui::lite`) 复用同一套滑条与预设宫格原语,
/// 保证"两版手感一致"，同时避免把 40 行绘制代码复制两份。
#[allow(clippy::too_many_arguments)]
pub(super) fn slider_row(
    ui: &mut egui::Ui,
    th: &Theme,
    icon: &str,
    label: &str,
    hint: &str,
    tip: &str,
    value: &mut u32,
    range: RangeInclusive<u32>,
    step: f64,
    suffix: &str,
) -> bool {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(icon).size(13.0).color(th.accent));
        ui.label(egui::RichText::new(label).size(13.0).color(th.text));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new(format!("{value}{suffix}"))
                    .size(13.0)
                    .strong()
                    .family(Theme::font_bold())
                    .color(th.accent_text),
            );
        });
    });

    // 滑轨吃满整列宽 (数值已在上行自绘, 关掉内置数值文本)
    let old = ui.spacing().slider_width;
    ui.spacing_mut().slider_width = (ui.available_width() - 6.0).max(80.0);
    let resp = ui
        .add(egui::Slider::new(value, range).step_by(step).show_value(false))
        .on_hover_text(tip);
    ui.spacing_mut().slider_width = old;

    if !hint.is_empty() {
        ui.label(egui::RichText::new(hint).size(11.5).color(th.hint));
    }
    ui.add_space(SP_XS);
    resp.changed()
}

/// 复选框行: 勾选 + 一句话说明。
fn check_row(
    ui: &mut egui::Ui,
    th: &Theme,
    value: &mut bool,
    label: &str,
    hint: &str,
    tip: &str,
) -> bool {
    let changed = ui
        .checkbox(value, egui::RichText::new(label).size(13.0))
        .on_hover_text(tip)
        .changed();
    if !hint.is_empty() {
        ui.add_space(1.0);
        ui.label(egui::RichText::new(hint).size(11.5).color(th.hint));
    }
    changed
}

/// 预设宫格单块: 名称 + 一句手感 + (推荐星 / 选中勾), 整块可点。
#[allow(clippy::too_many_arguments)]
pub(super) fn preset_tile(
    ui: &mut egui::Ui,
    th: &Theme,
    name: &str,
    feel: &str,
    tip: &str,
    recommended: bool,
    selected: bool,
    w: f32,
) -> egui::Response {
    let h = 66.0;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::click());
    if !ui.is_rect_visible(rect) { return response; }
    let response = response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tip);
    let hover = ui.ctx().animate_bool_with_time(
        egui::Id::new("audio_preset_tile").with(name),
        response.hovered(),
        0.12,
    );

    let radius = 10.0;
    let p = ui.painter_at(rect);
    p.rect_filled(rect, radius, if selected { th.accent_soft } else { th.card_alt });
    if hover > 0.01 && !selected {
        let a = (hover * if th.dark { 12.0 } else { 7.0 }) as u8;
        p.rect_filled(
            rect,
            radius,
            if th.dark {
                egui::Color32::from_rgba_unmultiplied(255, 255, 255, a)
            } else {
                egui::Color32::from_rgba_unmultiplied(0, 0, 0, a)
            },
        );
    }
    let stroke = if selected {
        egui::Stroke::new(1.4, th.accent)
    } else if hover > 0.5 {
        egui::Stroke::new(1.0, th.stroke_strong)
    } else {
        egui::Stroke::new(1.0, th.stroke)
    };
    p.rect_stroke(rect, radius, stroke, egui::StrokeKind::Inside);

    // 名称
    p.text(
        egui::pos2(rect.left() + 12.0, rect.top() + 11.0),
        egui::Align2::LEFT_TOP,
        name,
        egui::FontId::proportional(13.5),
        if selected { th.accent_text } else { th.heading },
    );

    // 角标: 选中 → 勾; 否则推荐 → 星
    if selected {
        p.text(
            egui::pos2(rect.right() - 10.0, rect.top() + 10.0),
            egui::Align2::RIGHT_TOP,
            ic::CHECK,
            egui::FontId::proportional(13.0),
            th.accent,
        );
    } else if recommended {
        p.text(
            egui::pos2(rect.right() - 10.0, rect.top() + 10.0),
            egui::Align2::RIGHT_TOP,
            ic::STAR,
            egui::FontId::proportional(12.0),
            th.warn,
        );
    }

    // 一句手感 (自动换行)
    let galley = p.layout(
        feel.to_string(),
        egui::FontId::proportional(11.5),
        th.hint,
        (w - 26.0).max(40.0),
    );
    p.galley(egui::pos2(rect.left() + 12.0, rect.top() + 32.0), galley, th.hint);

    if response.has_focus() {
        p.rect_stroke(
            rect.expand(1.5),
            radius + 1.5,
            egui::Stroke::new(2.0, th.accent),
            egui::StrokeKind::Outside,
        );
    }
    response
}

/// 预设名 → (场景一句话, 手感一句话)。宫格用短的, 悬停出长的。
pub(super) fn preset_copy(name: &str) -> (&'static str, &'static str) {
    match name {
        // ★R2.19c: B/C 三档（「清晰音效」= 中频清楚，不是"只跟人声"）
        "清晰音效" => ("打游戏 / 看剧情（推荐）", "人声与技能音效清楚，轰鸣和 BGM 压低"),
        "全频强烈" => ("要最猛的裸手感", "所有声音都直接震，不加筛选"),
        // ★R2.19d: A 经典六档 —— 首档按 Owner 要求改名，参数与文案只做贴合新名的微调
        "音效清晰" => ("打游戏 / 看剧情（实测最佳）", "人声与音效频段清楚，杂音不理"),
        "轻柔细腻" => ("轻声内容（实测次佳）", "细腻微颤，轻声也有反馈"),
        "游戏强劲" => ("打击感拉满", "招招猛震，压制背景音乐"),
        "低频沉浸" => ("看电影 / 大场面", "爆炸低音，轰隆感拉满"),
        "全频强劲" => ("要最猛的裸手感", "所有声音都直接震"),
        // ★D 模式 7 档（原版 Xbox 路线：默认「Xbox 均衡」= 原版核心参数，
        // 其余为 Xbox 参数变体；旧档名保留只为配置兼容，不再代表 lowpass/envelope/multiband）。
        // 场景 = 什么时候用；手感 = 这一档的听感/体感特点。
        "Xbox 均衡" | "XBOX 均衡自然" => ("日常游戏（推荐）", "力度适中，保留熟悉的自然手感"),
        "Xbox 冲击" | "XBOX 打击强劲" => ("动作 / 格斗", "第一下更有力，短音效冲击更明显"),
        "Xbox 持久" | "XBOX 久玩轻松" => ("想让手柄少震一些", "减轻持续震动，保留轻量音效反馈"),
        "D 低通柔和" | "XBOX 轻柔舒缓" => ("偏爱轻柔反馈", "起震更缓、峰值更低，不突然顶手"),
        "D 包络饱满" | "XBOX 余震绵长" => ("喜欢柔长的收尾", "短音效之后缓缓收尾，余震更长"),
        "D 多频厚重" | "XBOX 厚重有力" => ("爆炸 / 大场面", "突出左侧低频马达，震动更有分量"),
        "D 干净利落" | "XBOX 音效清晰" => ("偏爱一下一下的反馈", "减轻持续背景反馈，短音效收尾更快"),
        _ => ("排障用", "总强度 0%：引擎在跑但不震，用来确认其它环节"),
    }
}

/// 小统计块: 数值 (16 粗) + 标签。
fn mini_stat(ui: &mut egui::Ui, th: &Theme, label: &str, value: &str, color: egui::Color32, tip: &str) {
    ui.vertical(|ui| {
        ui.label(
            egui::RichText::new(value)
                .size(16.0)
                .strong()
                .family(Theme::font_bold())
                .color(color),
        );
        ui.label(th.hint_text(label))
            .on_hover_text(tip);
    });
}

/// 判定横幅: 告诉玩家"现在为什么震 / 为什么不震"。
fn mode_banner(ui: &mut egui::Ui, th: &Theme, mode: u8) {
    let (glyph, text, fg, bg) = match mode {
        mapping::MODE_MUSIC => (
            ic::MUSIC_NOTES,
            "当前判定：背景音乐段 —— 连续震动被压住，只有鼓点（节奏力度）和够响的音效会震",
            th.info,
            egui::Color32::from_rgba_unmultiplied(th.info.r(), th.info.g(), th.info.b(), 30),
        ),
        mapping::MODE_QUIET => (
            ic::SPEAKER_SLASH,
            "当前判定：安静段 —— 手柄保持安静，不会乱震",
            th.warn,
            th.warn_soft,
        ),
        mapping::MODE_VOCAL => (
            ic::MICROPHONE,
            "当前判定：人声/细节段 —— 轻微细腻的反馈，不会吵",
            th.accent_text,
            th.accent_soft,
        ),
        _ => (
            ic::GAME_CONTROLLER,
            "当前判定：游戏音效段 —— 正常跟手震",
            th.good,
            th.good_soft,
        ),
    };
    egui::Frame::NONE
        .fill(bg)
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(glyph).size(14.0).color(fg));
                ui.add(
                    egui::Label::new(egui::RichText::new(text).size(12.5).color(fg)).wrap(),
                );
            });
        });
}

/// 5 频带频谱 (自绘): 底衬 + 网格 + 瞬时能量柱 + 峰值帽线。
fn draw_spectrum(ui: &mut egui::Ui, th: &Theme, t: &AudioTelemetry) {
    let desired = egui::vec2(ui.available_width(), 108.0);
    let (rect, _) = ui.allocate_exact_size(desired, egui::Sense::hover());
    if !ui.is_rect_visible(rect) { return; }
    let p = ui.painter_at(rect);
    let radius = 8.0;

    p.rect_filled(rect, radius, th.extreme);
    p.rect_stroke(
        rect,
        radius,
        egui::Stroke::new(1.0, th.stroke),
        egui::StrokeKind::Inside,
    );

    // 网格: 4 等分横线
    for i in 1..4 {
        let y = rect.top() + rect.height() * i as f32 / 4.0;
        p.hline(rect.x_range().shrink(10.0), y, egui::Stroke::new(1.0, th.stroke));
    }

    let label_h = 20.0;
    let base = rect.bottom() - label_h;
    let avail = (base - rect.top() - 12.0).max(8.0);
    let names = ["超低", "低", "中", "高", "超高"];
    let step = rect.width() / 5.0;

    let now_ms = crate::backend::BackendService::now_ms();
    let hot = t.last_onset_ms != 0 && now_ms.saturating_sub(t.last_onset_ms) < 150;

    for i in 0..5 {
        let bw = (step * 0.52).min(44.0);
        let x = rect.left() + step * i as f32 + (step - bw) / 2.0;

        // 轨道
        p.rect_filled(
            egui::Rect::from_min_size(egui::pos2(x, base - avail), egui::vec2(bw, avail)),
            4.0,
            th.faint,
        );

        // 瞬时能量柱
        let lvl = t.bands[i].clamp(0.0, 1.0);
        if lvl > 0.01 {
            let bh = (lvl * avail).max(2.0);
            p.rect_filled(
                egui::Rect::from_min_size(egui::pos2(x, base - bh), egui::vec2(bw, bh)),
                4.0,
                if hot { th.warn } else { th.accent },
            );
            // 顶端亮帽
            p.rect_filled(
                egui::Rect::from_min_size(egui::pos2(x, base - bh), egui::vec2(bw, 2.5)),
                1.5,
                th.accent_hover,
            );
        }

        // 峰值帽线 (慢落)
        let pk = t.band_peak[i].clamp(0.0, 1.0) * avail;
        if pk > 1.0 {
            p.hline(
                egui::Rangef::new(x, x + bw),
                base - pk,
                egui::Stroke::new(1.0, th.accent_text.gamma_multiply(0.6)),
            );
        }

        p.text(
            egui::pos2(x + bw / 2.0, rect.bottom() - label_h / 2.0),
            egui::Align2::CENTER_CENTER,
            names[i],
            egui::FontId::proportional(10.5),
            th.hint,
        );
    }
}

/// 单颗马达电平条 (标签 + 满宽滑条 + 右对齐百分比)。
fn motor_bar(ui: &mut egui::Ui, th: &Theme, label: &str, lvl: f32, color: egui::Color32) {
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), 26.0),
        egui::Sense::hover(),
    );
    if !ui.is_rect_visible(rect) { return; }
    let p = ui.painter_at(rect);
    let lvl = lvl.clamp(0.0, 1.0);

    p.text(
        egui::pos2(rect.left(), rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(12.0),
        th.text_weak,
    );
    p.text(
        egui::pos2(rect.right(), rect.center().y),
        egui::Align2::RIGHT_CENTER,
        format!("{:.0}%", lvl * 100.0),
        egui::FontId::proportional(12.0),
        color,
    );

    let x0 = rect.left() + 72.0;
    let x1 = rect.right() - 40.0;
    if x1 - x0 > 24.0 {
        let bar_h = 8.0;
        let bar = egui::Rect::from_min_size(
            egui::pos2(x0, rect.center().y - bar_h / 2.0),
            egui::vec2(x1 - x0, bar_h),
        );
        p.rect_filled(bar, bar_h / 2.0, th.faint);
        let w = (x1 - x0) * lvl;
        if w > 1.0 {
            p.rect_filled(
                egui::Rect::from_min_size(bar.min, egui::vec2(w, bar_h)),
                bar_h / 2.0,
                color,
            );
        }
    }
}
