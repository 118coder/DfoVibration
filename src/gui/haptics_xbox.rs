//! 独立 Xbox 实验版界面；来源：独立程序 UI 任务，2026-12-06。
//! 只负责显式启停和独立配置；Controller::stop 必须停止并 join 工作线程。
//! 接线交接：gui 声明本模块，独立 main 调用 run（--help 由 main 处理）；
//! 保存复用 crate::config::write_atomic(&Path, &str)，需 pub(crate) 可见。

use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use eframe::egui;

use super::theme::{self, SP_L, SP_S, Theme};
use crate::haptics_xbox::config::{Config, CoreParams, InputSource};
use crate::haptics_xbox::runtime::{Controller, RuntimeStatus};

const CONFIG_NAME: &str = "HapticsXbox.toml";

/// 独立窗口；不装配主程序、不启动采集、不运行 selfcheck。
pub fn run() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([800.0, 820.0])
            .with_min_inner_size([560.0, 480.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Haptics Xbox · 独立实验版",
        options,
        Box::new(|cc| {
            super::load_app_fonts(&cc.egui_ctx, crate::i18n::Language::SimplifiedChinese);
            cc.egui_ctx.set_style(theme::build_style(true));
            Ok(Box::new(HapticsXboxApp::new()))
        }),
    )
}

struct HapticsXboxApp {
    controller: Controller,
    config: Config,
    exe_dir: Option<PathBuf>,
    // 即使工作线程报错退出，也先显式 stop/join，再允许改配置或重新启动。
    session_active: bool,
    load_error: Option<String>,
    action_error: Option<String>,
    notice: String,
    trace_path: Option<PathBuf>,
    dark: bool,
}

impl HapticsXboxApp {
    fn new() -> Self {
        let mut app = Self {
            controller: Controller::new(),
            config: Config::default(),
            exe_dir: None,
            session_active: false,
            load_error: None,
            action_error: None,
            notice: "已停止。确认音频来源和目标后，点击开始。".into(),
            trace_path: None,
            dark: true,
        };
        match std::env::current_exe().and_then(|path| {
            path.parent()
                .map(std::path::Path::to_path_buf)
                .ok_or_else(|| std::io::Error::other("无法确定独立程序所在目录"))
        }) {
            Ok(dir) => {
                let path = dir.join(CONFIG_NAME);
                app.exe_dir = Some(dir);
                match std::fs::read_to_string(&path) {
                    Ok(text) => match Config::from_toml(&text) {
                        Ok(config) => {
                            app.config = config;
                            app.notice = "已读取独立配置，仍保持停止。".into();
                        }
                        Err(error) => {
                            app.load_error = Some(format!(
                                "{}：{error}。原文件已保留；本次使用默认值，禁止保存覆盖。请修复或移走该文件后重新打开程序。",
                                path.display()
                            ));
                        }
                    },
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                    Err(error) => {
                        app.load_error = Some(format!(
                            "无法读取 {}：{error}。禁止保存覆盖，请检查文件后重新打开程序。",
                            path.display()
                        ));
                    }
                }
            }
            Err(error) => app.load_error = Some(format!("无法定位程序目录：{error}")),
        }
        // 诊断记录必须在本次界面由用户亲自勾选，不能从磁盘自动开启。
        app.config.trace = false;
        app
    }

    fn locked(&self, status: &RuntimeStatus) -> bool {
        self.session_active || status.running || status.starting
    }

    fn start(&mut self) {
        self.action_error = None;
        let result = (|| {
            self.config.validate().map_err(|error| error.to_string())?;
            let dir = self.exe_dir.as_ref().ok_or("无法确定程序目录，不能开始")?;
            let path = if self.config.trace {
                let timestamp = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_err(|error| format!("无法生成诊断记录时间：{error}"))?
                    .as_nanos();
                let path = dir.join(format!(
                    "HapticsXbox-{timestamp}-{}.jsonl",
                    std::process::id()
                ));
                if path.try_exists().map_err(|error| error.to_string())? {
                    return Err("诊断记录文件已存在，请重新点击开始生成新文件".into());
                }
                path
            } else {
                // trace=false 时 runtime 不得打开此路径；UI 也不创建空日志。
                PathBuf::new()
            };
            self.controller.start(self.config.clone(), path.clone())?;
            self.session_active = true;
            self.trace_path = self.config.trace.then_some(path);
            self.notice = "已请求开始。修改参数前请先停止。".into();
            Ok::<(), String>(())
        })();
        if let Err(error) = result {
            self.action_error = Some(format!("开始失败：{error}"));
        }
    }

    fn stop(&mut self) {
        match self.controller.stop() {
            Ok(()) => {
                self.session_active = false;
                self.action_error = None;
                self.notice = "已停止并等待工作线程退出，可以修改参数。".into();
            }
            Err(error) => self.action_error = Some(format!("停止失败：{error}")),
        }
    }

    fn import_original(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("导入原版 Xbox .conf（只读取）")
            .add_filter("原版配置", &["conf"])
            .pick_file()
        else {
            return;
        };
        let result = std::fs::read_to_string(&path)
            .map_err(|error| error.to_string())
            .and_then(|text| {
                Config::import_original_conf(&text).map_err(|error| error.to_string())
            });
        match result {
            Ok(mut imported) => {
                // .conf 的源/目标不属于核心参数，保留本次界面的路由选择。
                imported.source = self.config.source.clone();
                imported.pads = self.config.pads;
                imported.trace = false;
                self.config = imported;
                self.action_error = None;
                self.notice = format!("已导入 {}，尚未保存；原 .conf 未改动。", path.display());
            }
            Err(error) => {
                self.action_error = Some(format!("导入失败，当前配置未改变：{error}"));
            }
        }
    }

    fn save(&mut self) {
        // 除了按钮禁用，也在写入入口保护损坏/不可读的原文件。
        if self.load_error.is_some() {
            self.action_error = Some("启动读取配置失败，本次禁止覆盖保存。".into());
            return;
        }
        let result = (|| {
            let dir = self.exe_dir.as_ref().ok_or("无法确定程序目录")?;
            let text = self.config.to_toml().map_err(|error| error.to_string())?;
            let path = dir.join(CONFIG_NAME);
            crate::config::write_atomic(&path, &text)
                .map_err(|error| format!("{}：{error}", path.display()))?;
            Ok::<PathBuf, String>(path)
        })();
        match result {
            Ok(path) => {
                self.action_error = None;
                self.notice = format!(
                    "已保存到 {}。下次打开仍默认停止、诊断记录关闭。",
                    path.display()
                );
            }
            Err(error) => self.action_error = Some(format!("保存失败：{error}")),
        }
    }

    fn status_ui(&mut self, ui: &mut egui::Ui, th: Theme) {
        let status = self.controller.snapshot();
        let locked = self.locked(&status);
        th.card(ui, Some("运行状态"), |ui| {
            ui.horizontal_wrapped(|ui| {
                let (label, fg, bg) = if status.starting {
                    ("正在启动", th.warn, th.warn_soft)
                } else if status.running {
                    ("运行中", th.good, th.good_soft)
                } else if self.session_active {
                    ("运行已结束，请点击停止完成清理", th.warn, th.warn_soft)
                } else {
                    ("已停止", th.text_weak, th.faint)
                };
                th.badge(ui, label, fg, bg);
                if ui
                    .add_enabled(!locked && self.exe_dir.is_some(), th.primary_button("开始"))
                    .clicked()
                {
                    self.start();
                }
                if ui
                    .add_enabled(locked, th.secondary_button("停止"))
                    .clicked()
                {
                    self.stop();
                }
            });
            ui.label(th.body(format!(
                "当前来源：{}",
                if status.source.is_empty() {
                    "尚未采集"
                } else {
                    &status.source
                }
            )));
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    th.body(format!("左 L：{}", status.last_output[0]))
                        .color(th.motor_l),
                );
                ui.label(
                    th.body(format!("右 R：{}", status.last_output[1]))
                        .color(th.motor_r),
                );
                ui.label(th.hint_text("XInput 值 0–65535"));
            });
            ui.label(th.weak(format!(
                "音频包 {}  /  处理块 {}  /  写入 {}",
                status.packets, status.blocks, status.writes
            )));
            if let Some(error) = &status.error {
                ui.label(th.body(format!("运行错误：{error}")).color(th.bad));
            }
            if let Some(path) = &self.trace_path {
                ui.label(th.hint_text(format!("本次诊断记录：{}", path.display())));
            }
        });
    }

    fn source_ui(&mut self, ui: &mut egui::Ui, th: Theme) {
        th.card(ui, Some("音频来源与目标"), |ui| {
            ui.horizontal_wrapped(|ui| {
                let desktop = matches!(self.config.source, InputSource::Desktop);
                if ui.selectable_label(desktop, "Desktop · 整个桌面").clicked() {
                    self.config.source = InputSource::Desktop;
                }
                if ui
                    .selectable_label(!desktop, "Process · 指定进程")
                    .clicked()
                    && desktop
                {
                    self.config.source = InputSource::Process {
                        pid: 0,
                        name: "DFO.exe".into(),
                    };
                }
            });
            if let InputSource::Process { pid, name } = &mut self.config.source {
                ui.horizontal_wrapped(|ui| {
                    ui.label(th.body("进程名"));
                    ui.text_edit_singleline(name);
                    ui.label(th.body("PID"));
                    ui.add(egui::DragValue::new(pid).range(0..=u32::MAX).speed(1));
                });
                ui.label(
                    th.hint_text(
                        "PID 为 0 时按名称查找，默认 DFO.exe；填写非零 PID 时使用该进程。",
                    ),
                );
            } else {
                ui.label(th.hint_text("采集桌面混音，其他应用播放的声音也会参与震动。"));
            }
            ui.add_space(SP_S);
            ui.horizontal_wrapped(|ui| {
                ui.label(th.body("目标手柄"));
                for (index, enabled) in self.config.pads.iter_mut().enumerate() {
                    ui.checkbox(enabled, format!("{} 号", index + 1));
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut self.config.enable_left, "左马达 L");
                ui.checkbox(&mut self.config.enable_right, "右马达 R");
            });
            if !self.config.pads.iter().any(|on| *on)
                || !(self.config.enable_left || self.config.enable_right)
            {
                ui.label(
                    th.hint_text("当前未选择目标或马达，不会产生震动输出。")
                        .color(th.warn),
                );
            }
        });
    }

    fn params_ui(&mut self, ui: &mut egui::Ui, th: Theme) {
        th.card(ui, Some("原版 Xbox 参数"), |ui| {
            ui.label(th.hint_text("直接编辑原生数值；门限、冲击和输出上限使用 0–255 标度。"));
            egui::Grid::new("xbox_main_params").show(ui, |ui| {
                let p = &mut self.config.params;
                float_row(ui, th, "输入增益 gain", &mut p.gain, 0.01, 2);
                float_row(ui, th, "死区 deadzone", &mut p.deadzone, 0.001, 3);
                int_row(ui, th, "输出门限 output_gate", &mut p.output_gate);
                float_row(ui, th, "响应曲线 gamma", &mut p.gamma, 0.01, 2);
                float_row(ui, th, "起振 attack_ms", &mut p.attack_ms, 0.1, 1);
                float_row(ui, th, "收振 release_ms", &mut p.release_ms, 0.1, 1);
                int_row(ui, th, "输出上限 max_output", &mut p.max_output);
            });
            ui.add_space(SP_S);
            ui.collapsing("高级参数", |ui| {
                egui::Grid::new("xbox_advanced_params").show(ui, |ui| {
                    advanced_rows(ui, th, &mut self.config.params);
                    ui.label(th.body("输出周期 period_ms"));
                    ui.add(
                        egui::DragValue::new(&mut self.config.period_ms)
                            .range(1..=2000)
                            .speed(1),
                    );
                    ui.end_row();
                    float_row(
                        ui,
                        th,
                        "马达增益 motor_gain",
                        &mut self.config.motor_gain,
                        0.01,
                        2,
                    );
                    float_row(
                        ui,
                        th,
                        "震动倍率 vib_multiplier",
                        &mut self.config.vib_multiplier,
                        0.01,
                        2,
                    );
                });
                ui.label(th.hint_text("原版对照：周期 8 ms，马达增益和震动倍率均为 1。"));
            });
        });
    }

    fn config_ui(&mut self, ui: &mut egui::Ui, th: Theme) {
        th.card(ui, Some("独立配置"), |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add(th.secondary_button("恢复本次原版对照配置"))
                    .clicked()
                {
                    self.config = Config::default();
                    self.config.trace = false;
                    self.action_error = None;
                    self.notice = "已恢复原版对照默认配置（含来源和目标），尚未保存。".into();
                }
                if ui.add(th.secondary_button("导入原版 .conf")).clicked() {
                    self.import_original();
                }
                if ui
                    .add_enabled(self.load_error.is_none(), th.primary_button("保存独立配置"))
                    .clicked()
                {
                    self.save();
                }
            });
            ui.checkbox(&mut self.config.trace, "本次运行记录诊断数据（JSONL）");
            ui.label(th.hint_text("勾选后，每次点击开始都会在独立 exe 旁生成新的时间戳文件。"));
            if let Some(dir) = &self.exe_dir {
                ui.label(th.hint_text(format!("保存位置：{}", dir.join(CONFIG_NAME).display())));
            }
            ui.label(
                th.hint_text(
                    "只有点击保存才写入 HapticsXbox.toml；不修改原版 .conf 或主程序配置。",
                ),
            );
        });
    }
}

impl eframe::App for HapticsXboxApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let th = Theme::new(self.dark);
        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(th.bg)
                    .inner_margin(egui::Margin::same(SP_L as i8)),
            )
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(th.h1("Haptics Xbox"));
                    th.badge(ui, "独立实验版", th.warn, th.warn_soft);
                    if ui.checkbox(&mut self.dark, "深色").changed() {
                        ctx.set_style(theme::build_style(self.dark));
                    }
                });
                ui.label(th.hint_text("独立音频 → Xbox 震动对照工具。默认停止，需要手动开始。"));
                ui.add_space(SP_S);
                // 启停区固定可见，不随下方参数滚出窗口。
                self.status_ui(ui, th);
                if let Some(error) = &self.load_error {
                    ui.label(th.body(error).color(th.bad));
                }
                if let Some(error) = &self.action_error {
                    ui.label(th.body(error).color(th.bad));
                }
                ui.label(th.weak(&self.notice));
                // 动作后重新取状态，避免点击开始当帧仍能修改参数。
                let locked = self.locked(&self.controller.snapshot());
                if locked {
                    ui.label(th.body("参数已锁定，请先点击停止再修改。").color(th.warn));
                }
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.add_enabled_ui(!locked, |ui| {
                        self.source_ui(ui, th);
                        self.params_ui(ui, th);
                        self.config_ui(ui, th);
                    });
                });
            });
        ctx.request_repaint_after(Duration::from_millis(100));
    }
}

impl Drop for HapticsXboxApp {
    fn drop(&mut self) {
        // stop 的契约包括 join；关闭窗口不遗留采集或输出工作线程。
        let _ = self.controller.stop();
    }
}

fn float_row(
    ui: &mut egui::Ui,
    th: Theme,
    label: &str,
    value: &mut f32,
    speed: f64,
    decimals: usize,
) {
    ui.label(th.body(label));
    // 仅设置显示精度和拖动步长；不把导入的小数或原生参数量化成百分比。
    ui.add(
        egui::DragValue::new(value)
            .speed(speed)
            .min_decimals(decimals)
            .max_decimals(6),
    );
    ui.end_row();
}

fn int_row(ui: &mut egui::Ui, th: Theme, label: &str, value: &mut i32) {
    ui.label(th.body(label));
    ui.add(egui::DragValue::new(value).speed(1));
    ui.end_row();
}

fn advanced_rows(ui: &mut egui::Ui, th: Theme, p: &mut CoreParams) {
    int_row(ui, th, "冲击 kick", &mut p.kick);
    float_row(ui, th, "冲击时长 kick_ms", &mut p.kick_ms, 0.1, 1);
    float_row(
        ui,
        th,
        "自适应底噪 adaptive_floor",
        &mut p.adaptive_floor,
        0.01,
        2,
    );
    float_row(
        ui,
        th,
        "瞬态强调 transient_focus",
        &mut p.transient_focus,
        0.01,
        2,
    );
    float_row(
        ui,
        th,
        "疲劳保护 fatigue_protect",
        &mut p.fatigue_protect,
        0.01,
        2,
    );
    float_row(
        ui,
        th,
        "背景保护 background_protect",
        &mut p.background_protect,
        0.01,
        2,
    );
}
