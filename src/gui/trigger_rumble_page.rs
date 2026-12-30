use crate::config::{
    ForceFeedbackTriggerConfig, TriggerCurve, TriggerCurvePoint, TriggerMotorConfig,
    TriggerRumbleMode,
};
use crate::ui_api::TriggerConnection;
use egui_phosphor::variants::regular as ic;

use super::audio_page::slider_row;
use super::theme::{SP_L, SP_M, SP_S, SP_XS, Theme};
use super::{SorahkGui, egui, widgets};

const PLOT_SIZE: f32 = 320.0;
const PLOT_MARGIN: egui::Vec2 = egui::vec2(68.0, 70.0);
const PLOT_OFFSET: egui::Vec2 = egui::vec2(42.0, 26.0);
const HANDLE_HIT_RADIUS: f32 = 16.0;

impl SorahkGui {
    pub(super) fn render_trigger_rumble_page(&mut self, ui: &mut egui::Ui) {
        let th = self.theme();
        let enabled = self.backend.with_config(|c| {
            [c.trigger_rumble.left, c.trigger_rumble.right].into_iter().any(TriggerMotorConfig::has_feedback)
        });
        let betop = self.backend.betop_detected();
        let linear = self.backend.betop_linear_detected();
        let force_model = self.backend.force_trigger_detected();
        // 扫到 HID 型号 ≠ 已连接到实际扳机输出通道。先显示当前开关和白名单状态。
        let status = if !enabled {
            "左右扳机当前无震动输出"
        } else if self.backend.trigger_rumble_waiting_game() {
            "等待白名单游戏进入前台"
        } else {
            match self.backend.trigger_rumble_connection() {
                TriggerConnection::Usb => "已检测到 Xbox 手柄 · USB 直连",
                TriggerConnection::Bluetooth => "已检测到 Xbox 手柄 · 蓝牙",
                TriggerConnection::Windows => "已连接手柄 · Windows 通用接口",
                TriggerConnection::None if force_model || linear => "已识别北通型号 · 等待扳机通道连接",
                TriggerConnection::None if betop => "已检测到北通手柄 · 该型号未确认扳机震动支持",
                TriggerConnection::None => "等待支持扳机震动的手柄连接",
            }
        };
        super::trigger_preset_dialog::preset_bar(ui, &th, &self.backend, status);
        self.pad_brand_line(ui, &th);
        ui.add_space(SP_M);
        // ★音频反馈混合卡片紧跟「扳机配置」下方: 它属于扳机功能, 与预设/开关同屏,
        // 避免用户滚到页面底部才看到。
        self.audio_feedback_mix_card(ui, &th);
        ui.add_space(SP_M);

        let mut config = self.backend.with_config(|c| c.trigger_rumble);

        let left_changed;
        let right_changed;
        if ui.available_width() >= 900.0 {
            let mut lc = false;
            let mut rc = false;
            widgets::split_cols(ui, 2, SP_M, |ui, i| {
                if i == 0 {
                    lc = motor_card(ui, &th, "左扳机 LT", th.motor_l, &mut config.left);
                } else {
                    rc = motor_card(ui, &th, "右扳机 RT", th.motor_r, &mut config.right);
                }
            });
            left_changed = lc;
            right_changed = rc;
        } else {
            left_changed = motor_card(ui, &th, "左扳机 LT", th.motor_l, &mut config.left);
            ui.add_space(SP_M);
            right_changed = motor_card(ui, &th, "右扳机 RT", th.motor_r, &mut config.right);
        }
        if left_changed || right_changed {
            self.backend.update_trigger_rumble(config);
        }

        if enabled {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
        }
    }

    /// ★音频反馈混合模式卡片 (扳机页专属): 开关 + 音频占比权重 + 按下屏蔽握把。
    /// 配置存在 AudioHapticsConfig, 但语义完全属于扳机, 故放在扳机页而非音频页。
    fn audio_feedback_mix_card(&mut self, ui: &mut egui::Ui, th: &Theme) {
        let audio = self.backend.with_config(|c| c.audio_haptics.clone());
        th.card_with_actions(
            ui,
            Some("音频反馈混合"),
            |ui| {
                th.badge(
                    ui,
                    if audio.trigger_audio_mix_enabled { "已开启" } else { "已关闭" },
                    if audio.trigger_audio_mix_enabled { th.good } else { th.hint },
                    if audio.trigger_audio_mix_enabled { th.good_soft } else { th.faint },
                );
            },
            |ui| {
                ui.label(th.hint_text(
                    "扳机按下的瞬间，把游戏声音的动态信号搬到扳机马达上——音量越大震得越强，\n\
                     节奏和游戏完全同步。",
                ));
                ui.add_space(SP_XS);

                let mut mix_on = audio.trigger_audio_mix_enabled;
                if widgets::check_row(
                    ui, th, &mut mix_on,
                    "启用音频反馈混合",
                    "开: 扳机按下期间按权重混入音频信号; 关: 扳机只走行程曲线 (老行为)",
                    "和 DFO 混合震动一样按权重决定谁优先。关掉后扳机震动与音频震动各自独立，行为与旧版一致。",
                ) {
                    self.backend.update_audio_config(|a| a.trigger_audio_mix_enabled = mix_on);
                }
                if audio.trigger_audio_mix_enabled {
                    ui.add_space(SP_XS);
                    let mut weight = audio.trigger_audio_weight_pct;
                    if slider_row(
                        ui, th, ic::SLIDERS, "音频占比",
                        "滑杆 = 音频权重：0 纯行程 / 100 纯音频 · 中间按比例混合",
                        "0% = 扳机只按物理行程震(静态)；100% = 扳机按下后强度完全跟音量走(动态)；中间 = 行程×(1-w)+音频×w。音量越大，扳机震动越强。",
                        &mut weight, 0..=100u32, 1.0, "%",
                    ) {
                        self.backend.update_audio_config(|a| a.trigger_audio_weight_pct = weight);
                    }
                    ui.add_space(SP_XS);
                    let mut mute = audio.trigger_mute_grip_on_press;
                    if widgets::check_row(
                        ui, th, &mut mute,
                        "按下瞬间屏蔽音频震动",
                        "开: 扳机按下期间握把音频震动让位给扳机; 关: 两路互不干扰",
                        "避免同一路音频信号既驱动握把又驱动扳机造成叠加过吵。松开扳机后握把音频震动自动恢复。",
                    ) {
                        self.backend.update_audio_config(|a| a.trigger_mute_grip_on_press = mute);
                    }
                }
            },
        );
    }

    /// ★力反馈扳机独立页面: 单独一个导航项, 卡片独占整页。
    /// 与扳机震动页同源渲染 (同一张卡片), 但不再嵌在扳机页里。
    pub(super) fn render_force_feedback_page(&mut self, ui: &mut egui::Ui) {
        let th = self.theme();
        self.force_feedback_trigger_card(ui, &th);
        let enabled = self.backend.with_config(|c| c.force_feedback_trigger.enabled);
        if enabled {
            // 识别状态会随手柄插拔变化, 开着的时候持续刷新。
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
        }
    }

    /// ★力反馈扳机卡片 (北通70 系列): 原生模式 + 音频震动力反馈模式 + 权重混合。
    /// 配置独立于"扳机震动", 仅在识别到北通70 力反馈扳机且总开关打开时输出。
    fn force_feedback_trigger_card(&mut self, ui: &mut egui::Ui, th: &Theme) {
        let config = self.backend.with_config(|c| c.force_feedback_trigger);
        let detected = self.backend.force_trigger_detected();

        let badge_text = if !config.enabled {
            "未启用"
        } else if detected {
            "已识别北通70"
        } else {
            "等待北通70手柄"
        };
        let badge_color = if config.enabled && detected {
            th.good
        } else if config.enabled {
            th.hint
        } else {
            th.faint
        };
        let badge_bg = if config.enabled && detected {
            th.good_soft
        } else {
            th.faint
        };

        th.card_with_actions(
            ui,
            Some("力反馈扳机"),
            |ui| {
                th.badge(ui, badge_text, badge_color, badge_bg);
            },
            |ui| {
                ui.label(th.hint_text(
                    "北通70 系列手柄的力反馈扳机: 可按扣动行程出力,\n\
                     也可用系统声音实时驱动扳机震动 (仅在按下扳机时触发)。",
                ));
                ui.add_space(SP_XS);

                let mut enabled = config.enabled;
                if widgets::check_row(
                    ui, th, &mut enabled,
                    "启用力反馈扳机",
                    "启用条件: 总开关开 + 已连接北通70 力反馈扳机",
                    "关闭后此功能完全不参与输出, 与旧版一致。默认关闭。",
                ) {
                    self.backend.update_force_feedback(ForceFeedbackTriggerConfig {
                        enabled, ..config
                    });
                }
                if !config.enabled {
                    ui.label(th.hint_text("打开总开关后, 下面两种模式才会生效。"));
                } else {
                    if !detected {
                        ui.label(th.hint_text(
                            "当前未识别到北通70 力反馈扳机。请确认手柄为鲲鹏70 系列且已连接。",
                        ));
                    }
                    ui.add_space(SP_XS);

                    let mut native = config.native_enabled;
                    if widgets::check_row(
                        ui, th, &mut native,
                        "原生模式 (默认开)",
                        "开: 按扳机扣动行程输出力反馈, 扣得越深力度越大",
                        "手柄自身的力反馈扳机能力, 与游戏声音无关。",
                    ) {
                        self.backend.update_force_feedback(ForceFeedbackTriggerConfig {
                            native_enabled: native, ..config
                        });
                    }

                    let mut audio = config.audio_enabled;
                    if widgets::check_row(
                        ui, th, &mut audio,
                        "音频震动力反馈 (默认关)",
                        "开: 读系统声音实时驱动扳机, 仅按下扳机时震动",
                        "音量越大、节奏越强, 扳机震动越明显; 松开扳机立即停止。",
                    ) {
                        self.backend.update_force_feedback(ForceFeedbackTriggerConfig {
                            audio_enabled: audio, ..config
                        });
                    }

                    if config.native_enabled && config.audio_enabled {
                        ui.add_space(SP_XS);
                        let mut weight = config.audio_weight_pct;
                        if slider_row(
                            ui, th, ic::SLIDERS, "音频权重",
                            "0 = 纯原生行程力反馈 · 100 = 纯音频驱动 · 中间按比例混合",
                            "只有两种模式同时开启时生效。数值越大, 音频越主导, 行程力反馈越弱。默认 50%。",
                            &mut weight, 0..=100u32, 1.0, "%",
                        ) {
                            self.backend.update_force_feedback(ForceFeedbackTriggerConfig {
                                audio_weight_pct: weight, ..config
                            });
                        }
                    }

                    ui.add_space(SP_XS);
                    let mut left = config.left_strength_pct;
                    if slider_row(
                        ui, th, ic::SLIDERS, "左扳机强度",
                        "左扳机力反馈的最大力度 %",
                        "两种模式共用此上限; 0 = 左扳机不输出。默认 60%。",
                        &mut left, 0..=100u32, 1.0, "%",
                    ) {
                        self.backend.update_force_feedback(ForceFeedbackTriggerConfig {
                            left_strength_pct: left, ..config
                        });
                    }
                    let mut right = config.right_strength_pct;
                    if slider_row(
                        ui, th, ic::SLIDERS, "右扳机强度",
                        "右扳机力反馈的最大力度 %",
                        "两种模式共用此上限; 0 = 右扳机不输出。默认 60%。",
                        &mut right, 0..=100u32, 1.0, "%",
                    ) {
                        self.backend.update_force_feedback(ForceFeedbackTriggerConfig {
                            right_strength_pct: right, ..config
                        });
                    }
                }
            },
        );
    }
}

fn motor_card(
    ui: &mut egui::Ui,
    th: &Theme,
    title: &str,
    dot_color: egui::Color32,
    config: &mut TriggerMotorConfig,
) -> bool {
    let before = *config;
    ui.push_id(title, |ui| {
        th.card(ui, None, |ui| {
            ui.horizontal(|ui| {
                let (dot_rect, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                ui.painter().circle_filled(dot_rect.center(), 3.5, dot_color);
                ui.label(th.h2(title));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    widgets::switch(ui, th, &mut config.enabled).on_hover_text(title);
                    ui.add_space(SP_XS);
                    ui.label(th.hint_text(if config.enabled { "已开启" } else { "已关闭" }));
                });
            });

            ui.add_space(SP_S);
            curve_editor(ui, th, config);

            ui.add_space(SP_S);
            let mode_idx = match config.mode {
                TriggerRumbleMode::Hold => 0,
                TriggerRumbleMode::Pulse => 1,
            };
            let mode_w = ui.available_width().min(280.0);
            if let Some(pick) = widgets::mode_segment(
                ui,
                th,
                mode_idx,
                &["按住持续震", "单次震动"],
                &[
                    "扣过最右点后保持该点的力度，松手时沿曲线返回。",
                    "扣到最右点后按设置延续震动，完全松开后可再触发。",
                ],
                if title.contains("LT") { "trigger_mode_lt" } else { "trigger_mode_rt" },
                mode_w,
            ) {
                config.mode = if pick == 0 {
                    TriggerRumbleMode::Hold
                } else {
                    TriggerRumbleMode::Pulse
                };
            }
            ui.add_space(SP_XS);
            let (tail, hint) = match config.mode {
                TriggerRumbleMode::Hold => (
                    &mut config.release_ms,
                    "扣过最右点后保持该点的力度，松手时沿曲线返回。",
                ),
                TriggerRumbleMode::Pulse => (
                    &mut config.pulse_ms,
                    "扣到最右点后按设置延续震动，完全松开后可再触发。",
                ),
            };
            ui.add(egui::Slider::new(tail, 0..=1000).suffix(" ms").step_by(10.0).text("结束后延续"));
            ui.label(th.hint_text(hint));
        });
    });
    before != *config
}

fn curve_editor(ui: &mut egui::Ui, th: &Theme, config: &mut TriggerMotorConfig) {
    let before = config.points();
    let mut points = before;
    let side = (ui.available_width() - PLOT_MARGIN.x).clamp(64.0, PLOT_SIZE);

    if ui.available_width() >= PLOT_SIZE + PLOT_MARGIN.x + SP_L + 248.0 {
        ui.horizontal_top(|ui| {
            curve_plot(ui, th, &mut points, config.mode, side);
            ui.add_space(SP_L);
            ui.vertical(|ui| {
                ui.add_space(SP_M);
                point_values(ui, th, &mut points);
            });
        });
    } else {
        curve_plot(ui, th, &mut points, config.mode, side);
        point_values(ui, th, &mut points);
    }
    let points = points.map(TriggerCurvePoint::bounded);
    if points != before {
        config.curve_points = Some(points);
    }
}

fn point_values(ui: &mut egui::Ui, th: &Theme, points: &mut [TriggerCurvePoint; 3]) {
    ui.label(th.hint_text("拖动圆点，也可以直接输入坐标。"));
    ui.add_space(SP_S);
    egui::Grid::new("curve_point_values").spacing(egui::vec2(SP_S, SP_XS)).show(ui, |ui| {
        ui.label(th.hint_text("点位"));
        ui.label(th.hint_text("扣动幅度"));
        ui.label(th.hint_text("震动强度"));
        ui.end_row();

        for (index, point) in points.iter_mut().enumerate() {
            ui.label(th.hint_text(format!("点 {}", index + 1)));
            ui.add(
                egui::DragValue::new(&mut point.travel_pct)
                    .range(0.0..=100.0)
                    .max_decimals(1)
                    .suffix("%"),
            )
            .on_hover_text(format!("点 {} 的扣动幅度", index + 1));
            ui.add(
                egui::DragValue::new(&mut point.strength_pct)
                    .range(0.0..=100.0)
                    .max_decimals(1)
                    .suffix("%"),
            )
            .on_hover_text(format!("点 {} 的震动强度", index + 1));
            ui.end_row();
        }
    });
}

#[derive(Clone, Copy)]
struct PointDrag {
    index: usize,
    offset: egui::Vec2,
}

fn curve_plot(
    ui: &mut egui::Ui,
    th: &Theme,
    points: &mut [TriggerCurvePoint; 3],
    mode: TriggerRumbleMode,
    side: f32,
) -> egui::Rect {
    let (area, response) = ui.allocate_exact_size(egui::Vec2::splat(side) + PLOT_MARGIN, egui::Sense::drag());
    let plot = egui::Rect::from_min_size(area.min + PLOT_OFFSET, egui::Vec2::splat(side));
    let pos = |travel: f64, strength: f64| {
        egui::pos2(
            plot.left() + side * travel as f32 / 100.0,
            plot.bottom() - side * strength as f32 / 100.0,
        )
    };
    let point_pos = |point: TriggerCurvePoint| pos(point.travel_pct, point.strength_pct);
    let nearest = |points: &[TriggerCurvePoint; 3], pointer: egui::Pos2| {
        points.iter().copied().enumerate()
            .map(|(index, point)| (index, point_pos(point).distance_sq(pointer)))
            .filter(|(_, distance)| *distance <= HANDLE_HIT_RADIUS.powi(2))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(index, _)| index)
    };
    let drag_id = response.id.with("curve_point");
    let button = egui::PointerButton::Primary;
    if response.drag_started_by(button) {
        let origin = ui.input(|input| input.pointer.press_origin());
        let drag = origin.and_then(|origin| {
            nearest(points, origin).map(|index| PointDrag {
                index,
                offset: point_pos(points[index]) - origin,
            })
        });
        ui.data_mut(|data| {
            data.remove::<PointDrag>(drag_id);
            if let Some(drag) = drag {
                data.insert_temp(drag_id, drag);
            }
        });
    }
    let drag = ui.data(|data| data.get_temp::<PointDrag>(drag_id));
    if (response.dragged_by(button) || response.drag_stopped_by(button))
        && let Some(drag) = drag
        && let Some(pointer) = response.interact_pointer_pos()
    {
        let handle = pointer + drag.offset;
        let travel = f64::from((handle.x - plot.left()) / side) * 100.0;
        let strength = f64::from((plot.bottom() - handle.y) / side) * 100.0;
        points[drag.index] = TriggerCurvePoint {
            travel_pct: travel.round(),
            strength_pct: strength.round(),
        }.bounded();
    }
    if response.drag_stopped_by(button) {
        ui.data_mut(|data| data.remove::<PointDrag>(drag_id));
    }
    let hovered = response.hover_pos().and_then(|pointer| nearest(points, pointer));
    let active = drag.filter(|_| response.dragged_by(button)).map(|drag| drag.index);
    if hovered.is_some() || active.is_some() {
        ui.ctx().set_cursor_icon(if active.is_some() {
            egui::CursorIcon::Grabbing
        } else {
            egui::CursorIcon::Grab
        });
    }

    let painter = ui.painter();
    let font = egui::FontId::proportional(12.0);
    painter.rect_filled(plot, 0.0, th.card_alt);
    for tick in [0, 25, 50, 75, 100] {
        let value = f64::from(tick);
        let grid = egui::Stroke::new(1.0, if tick == 0 || tick == 100 { th.stroke_strong } else { th.stroke });
        painter.line_segment([pos(value, 0.0), pos(value, 100.0)], grid);
        painter.line_segment([pos(0.0, value), pos(100.0, value)], grid);
        painter.text(
            pos(value, 0.0) + egui::vec2(0.0, 9.0), egui::Align2::CENTER_TOP,
            format!("{tick}%"), font.clone(), th.hint,
        );
        painter.text(
            pos(0.0, value) - egui::vec2(9.0, 0.0), egui::Align2::RIGHT_CENTER,
            format!("{tick}%"), font.clone(), th.hint,
        );
    }
    painter.text(
        plot.left_top() - egui::vec2(0.0, 12.0), egui::Align2::LEFT_BOTTOM,
        "震动强度", font.clone(), th.text,
    );
    painter.text(
        pos(50.0, 0.0) + egui::vec2(0.0, 27.0), egui::Align2::CENTER_TOP,
        "扣动幅度", font.clone(), th.text,
    );

    let curve = TriggerCurve::new(*points);
    let [first, _, last] = curve.points;
    let extension = egui::Stroke::new(1.5, th.text_weak);
    if first.travel_pct > 0.0 {
        painter.extend(egui::Shape::dashed_line(&[pos(0.0, 0.0), pos(first.travel_pct, 0.0), point_pos(first)], extension, 4.0, 4.0));
    }
    if mode == TriggerRumbleMode::Hold && last.travel_pct < 100.0 {
        painter.extend(egui::Shape::dashed_line(&[point_pos(last), pos(100.0, last.strength_pct)], extension, 4.0, 4.0));
    }

    let mut path = Vec::with_capacity(65);
    path.push(point_pos(first));
    for segment in 0..2 {
        let start = curve.points[segment].travel_pct;
        let span = curve.points[segment + 1].travel_pct - start;
        for step in 1..=32 {
            let t = f64::from(step) / 32.0;
            path.push(pos(start + span * t, curve.segment_strength(segment, t)));
        }
    }
    painter.add(egui::Shape::line(path, egui::Stroke::new(2.5, th.accent)));
    for (index, point) in points.iter().copied().enumerate() {
        let center = point_pos(point);
        let highlighted = hovered == Some(index) || active == Some(index);
        let radius = if highlighted { 10.0 } else { 8.5 };
        painter.circle(center, radius, th.card, egui::Stroke::new(if highlighted { 2.5 } else { 1.7 }, th.accent));
        painter.text(center, egui::Align2::CENTER_CENTER, index + 1, font.clone(), th.accent_text);
    }
    plot
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dragging_an_endpoint_across_the_other_points_keeps_its_identity() {
        let mut points = TriggerMotorConfig::default().points();
        let ctx = egui::Context::default();
        let mut render = |events| {
            let mut plot = egui::Rect::NOTHING;
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600.0, 600.0))),
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    plot = curve_plot(ui, &Theme::new(false), &mut points, TriggerRumbleMode::Hold, PLOT_SIZE);
                });
            });
            plot
        };
        let plot = render(vec![]);
        let from = plot.left_bottom();
        let to = plot.right_top() + egui::vec2(15.0, -15.0);
        let click = |pos, pressed| egui::Event::PointerButton {
            pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE,
        };

        render(vec![egui::Event::PointerMoved(from), click(from, true)]);
        render(vec![egui::Event::PointerMoved(to)]);
        render(vec![click(to, false)]);

        assert_eq!(points[0], TriggerCurvePoint { travel_pct: 100.0, strength_pct: 100.0 });
        assert_eq!(points[1].travel_pct, 50.0);
        assert_eq!(points[2].strength_pct, 40.0);
    }
}
