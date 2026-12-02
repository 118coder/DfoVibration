//! Device manager dialog for XInput and HID devices.
//!
//! Provides a GUI interface for managing connected controllers,
//! including vibration testing, deadzone configuration, and API selection.

use crate::config::DeviceApiPreference;
// ★R2.14 前后端分离: 设备信息类型经 backend 转发, 枚举/重置/测试震动走 backend 透传
use crate::backend::{HidDeviceInfo, XInputDeviceInfo};
use crate::gui::device_info::{get_device_model, get_hid_device_type, get_vendor_name};
use crate::i18n::CachedTranslations;
use crate::gui::theme::Theme;
use eframe::egui;

/// Device manager dialog state.
pub struct DeviceManagerDialog {
    /// XInput devices list
    xinput_devices: Vec<XInputDeviceInfo>,
    /// HID devices list  
    hid_devices: Vec<HidDeviceInfo>,
    /// Selected device for detailed view
    selected_device: Option<(u16, u16)>,
    /// Vibration intensity for left motor (0-65535)
    vibration_left: u16,
    /// Vibration intensity for right motor (0-65535)
    vibration_right: u16,
    /// Analog stick deadzone (0-32767)
    stick_deadzone: i16,
    /// Trigger activation threshold (0-255)
    trigger_threshold: u8,
    /// Vibration test duration timer
    vibration_test_until: Option<std::time::Instant>,
    /// Preferred API for each device (VID:PID -> API preference)
    device_api_preference: std::collections::HashMap<(u16, u16), DeviceApiPreference>,
    /// API preferences that changed and need to be saved
    changed_preferences: std::collections::HashMap<(u16, u16), DeviceApiPreference>,
    /// Last device refresh timestamp
    last_refresh: std::time::Instant,
    /// Cached preference lookups for current frame
    preference_cache: [Option<(u16, u16, DeviceApiPreference)>; 8],
    /// Cache hit counter for optimization metrics
    cache_hits: u8,
    /// Show all HID devices including keyboard and mouse
    show_all_hid_devices: bool,
    /// Devices to clear activation for
    devices_to_reactivate: Vec<(u16, u16)>,
}

/// Parses VID:PID device key into numeric tuple.
///
/// Expects hexadecimal format "VVVV:PPPP". Returns None on parse failure.
#[inline]
fn parse_device_key(key: &str) -> Option<(u16, u16)> {
    let (vid_str, pid_str) = key.split_once(':')?;
    let vid = u16::from_str_radix(vid_str, 16).ok()?;
    let pid = u16::from_str_radix(pid_str, 16).ok()?;
    Some((vid, pid))
}

/// Formats VID:PID tuple into string key for persistence.
///
/// Generates uppercase hexadecimal format "VVVV:PPPP".
#[inline]
fn format_device_key(vid: u16, pid: u16) -> String {
    // Pre-allocate exact size (4+1+4 = 9 chars)
    let mut result = String::with_capacity(9);
    use std::fmt::Write;
    let _ = write!(&mut result, "{:04X}:{:04X}", vid, pid);
    result
}

impl Default for DeviceManagerDialog {
    fn default() -> Self {
        Self {
            xinput_devices: Vec::new(),
            hid_devices: Vec::new(),
            selected_device: None,
            vibration_left: 32767,
            vibration_right: 32767,
            stick_deadzone: 7849,
            trigger_threshold: 30,
            vibration_test_until: None,
            device_api_preference: std::collections::HashMap::new(),
            changed_preferences: std::collections::HashMap::new(),
            last_refresh: std::time::Instant::now() - std::time::Duration::from_secs(1),
            preference_cache: [None; 8],
            cache_hits: 0,
            show_all_hid_devices: false,
            devices_to_reactivate: Vec::new(),
        }
    }
}

impl DeviceManagerDialog {
    /// Creates a new device manager dialog.
    pub fn new() -> Self {
        Self::default()
    }

    /// Loads API preferences from configuration.
    pub fn load_preferences(
        &mut self,
        preferences: &std::collections::HashMap<String, DeviceApiPreference>,
    ) {
        self.device_api_preference.clear();
        for (key, pref) in preferences {
            if let Some((vid, pid)) = parse_device_key(key) {
                self.device_api_preference.insert((vid, pid), *pref);
            }
        }
    }

    /// Extracts changed API preferences for persistence.
    #[inline]
    pub fn take_changed_preferences(
        &mut self,
    ) -> std::collections::HashMap<String, DeviceApiPreference> {
        let mut result = std::collections::HashMap::with_capacity(self.changed_preferences.len());
        for ((vid, pid), pref) in self.changed_preferences.drain() {
            result.insert(format_device_key(vid, pid), pref);
        }
        result
    }

    /// Extracts device reactivation requests.
    #[inline]
    pub fn take_devices_to_reactivate(&mut self) -> Vec<(u16, u16)> {
        std::mem::take(&mut self.devices_to_reactivate)
    }

    /// Retrieves API preference with frame-local caching.
    #[inline]
    fn get_preference_cached(&mut self, device_key: (u16, u16)) -> DeviceApiPreference {
        for slot in &self.preference_cache {
            if let Some((vid, pid, pref)) = slot
                && (*vid, *pid) == device_key
            {
                self.cache_hits = self.cache_hits.wrapping_add(1);
                return *pref;
            }
        }

        // Cache miss: query HashMap
        let pref = self
            .device_api_preference
            .get(&device_key)
            .copied()
            .unwrap_or(DeviceApiPreference::Auto);

        // Update cache (simple rotation strategy)
        let cache_idx = (device_key.0 ^ device_key.1) as usize % self.preference_cache.len();
        self.preference_cache[cache_idx] = Some((device_key.0, device_key.1, pref));

        pref
    }

    /// Invalidates preference cache for next frame.
    #[inline(always)]
    fn clear_preference_cache(&mut self) {
        self.preference_cache = [None; 8];
        self.cache_hits = 0;
    }

    /// Refreshes device lists from system APIs.
    pub fn refresh_devices(&mut self) {
        let now = std::time::Instant::now();
        if now.duration_since(self.last_refresh) < std::time::Duration::from_millis(100) {
            return;
        }

        self.xinput_devices = crate::backend::BackendService::enumerate_xinput_devices_static();
        self.hid_devices = crate::backend::BackendService::enumerate_hid_devices_static();
        self.last_refresh = now;
        self.clear_preference_cache();
    }

    /// Renders device manager dialog UI.
    pub fn render(
        &mut self,
        ctx: &egui::Context,
        dark_mode: bool,
        translations: &CachedTranslations,
        activated_devices: &std::collections::HashSet<(u16, u16)>,
    ) -> bool {
        self.clear_preference_cache();

        let mut should_close = false;
        let t = translations;

        // Auto-stop vibration after test duration
        if let Some(test_until) = self.vibration_test_until
            && std::time::Instant::now() > test_until
        {
            self.stop_all_vibrations();
            self.vibration_test_until = None;
        }

        // 现代化主题: 暗色 #11131C/#151823, 亮色 #FFFFFF/#F4F5FA, 强调紫 #7C8CF8/#6C5CE7
        let (bg_color, accent_color, section_bg, danger_color) = if dark_mode {
            (
                egui::Color32::from_rgb(20, 22, 28),    // 对话框背景 #11131C
                egui::Color32::from_rgb(152, 162, 255), // 强调紫 #7C8CF8
                egui::Color32::from_rgb(26, 29, 37),    // 分区卡片 #151823
                egui::Color32::from_rgb(229, 72, 77),  // 危险/停止
            )
        } else {
            (
                egui::Color32::from_rgb(255, 255, 255), // 对话框背景 #FFFFFF
                egui::Color32::from_rgb(94, 106, 210),  // 强调紫 #6C5CE7
                egui::Color32::from_rgb(244, 245, 250), // 分区卡片 #F4F5FA
                egui::Color32::from_rgb(225, 29, 72),   // 危险/停止
            )
        };

        egui::Window::new("device_manager")
            .id(egui::Id::new("device_manager_window"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .fixed_size([700.0, 530.0])
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .frame(
                egui::Frame::window(&ctx.style())
                    .fill(bg_color)
                    .corner_radius(egui::CornerRadius::same(16))
                    .stroke(egui::Stroke::NONE)
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 8],
                        blur: 24,
                        spread: 0,
                        color: egui::Color32::from_rgba_premultiplied(0, 0, 0, 60),
                    }),
            )
            .show(ctx, |ui| {
                ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
                    ui.add_space(25.0);

                    // 标题: 18px strong + 紫色强调
                    ui.label(
                        egui::RichText::new(t.device_manager_title())
                            .size(18.0)
                            .strong()
                            .color(accent_color),
                    );

                    ui.add_space(20.0);
                });

                // Header card with refresh/reset buttons (全宽卡片)
                egui::Frame::NONE
                    .fill(section_bg)
                    .corner_radius(14.0)
                    .inner_margin(egui::Margin::symmetric(16, 12))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(t.connected_devices_title())
                                    .size(16.0)
                                    .strong()
                                    .color(accent_color),
                            );

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let refresh_btn = egui::Button::new(
                                        egui::RichText::new(t.refresh_button())
                                            .size(13.0)
                                            .color(Theme::new(dark_mode).on_emphasis),
                                    )
                                    .fill(accent_color)
                                    .corner_radius(12.0)
                                    .min_size(egui::vec2(0.0, 32.0));

                                    if ui.add(refresh_btn).clicked() {
                                        self.refresh_devices();
                                    }

                                    /* 重置按钮: 重置手柄连接 (蓝牙重连) */
                                    let reset_btn = egui::Button::new(
                                        egui::RichText::new(t.reset_button())
                                            .size(13.0)
                                            .color(egui::Color32::WHITE),
                                    )
                                    .fill(danger_color)
                                    .corner_radius(12.0)
                                    .min_size(egui::vec2(0.0, 32.0));

                                    if ui.add(reset_btn).clicked() {
                                        crate::backend::BackendService::request_xinput_reset_static();
                                        self.refresh_devices();
                                    }
                                },
                            );
                        });
                    });

                ui.add_space(12.0);

                // Main content in scroll area with fixed height
                egui::ScrollArea::vertical()
                    .max_height(420.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        self.render_xinput_section(ui, dark_mode, t, activated_devices);
                        ui.add_space(15.0);
                        self.render_hid_section(ui, dark_mode, t, activated_devices);
                    });

                ui.add_space(18.0);

                // Close button - centered at bottom (强调紫 + 圆角12 + 高度36)
                ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
                    if ui
                        .add_sized(
                            [260.0, 36.0],
                            egui::Button::new(
                                egui::RichText::new(t.device_manager_close_button())
                                    .size(15.0)
                                    .color(Theme::new(dark_mode).on_emphasis)
                                    .strong(),
                            )
                            .fill(accent_color)
                            .corner_radius(12.0),
                        )
                        .clicked()
                    {
                        self.stop_all_vibrations();
                        should_close = true;
                    }

                    ui.add_space(10.0);
                });
            });

        should_close
    }

    /// Renders the XInput devices section.
    fn render_xinput_section(
        &mut self,
        ui: &mut egui::Ui,
        dark_mode: bool,
        t: &CachedTranslations,
        activated_devices: &std::collections::HashSet<(u16, u16)>,
    ) {
        let section_bg = if dark_mode {
            egui::Color32::from_rgb(26, 29, 37) // #151823
        } else {
            egui::Color32::from_rgb(244, 245, 250) // #F4F5FA
        };

        egui::Frame::NONE
            .fill(section_bg)
            .corner_radius(14.0)
            .inner_margin(egui::Margin::same(16))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(
                    egui::RichText::new(t.xinput_controllers_title())
                        .size(16.0)
                        .strong()
                        .color(Theme::new(dark_mode).accent),
                );

                ui.add_space(10.0);

                if self.xinput_devices.is_empty() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(20.0);
                        ui.label(
                            egui::RichText::new("(´・ω・`)")
                                .size(32.0)
                                .color(ui.style().visuals.weak_text_color()),
                        );
                        ui.add_space(8.0);
                        ui.label(
                            egui::RichText::new(t.no_controllers_connected())
                                .size(14.0)
                                .color(ui.style().visuals.weak_text_color()),
                        );
                        ui.add_space(20.0);
                    });
                } else {
                    let devices = self.xinput_devices.clone();
                    for device in &devices {
                        self.render_xinput_device(ui, device, dark_mode, t, activated_devices);
                        ui.add_space(8.0);
                    }
                }
            });
    }

    /// Renders a single XInput device card.
    fn render_xinput_device(
        &mut self,
        ui: &mut egui::Ui,
        device: &XInputDeviceInfo,
        dark_mode: bool,
        t: &CachedTranslations,
        activated_devices: &std::collections::HashSet<(u16, u16)>,
    ) {
        let card_bg = if dark_mode {
            egui::Color32::from_rgb(28, 31, 45) // #1C1F2D
        } else {
            egui::Color32::from_rgb(238, 239, 246) // #EEEFF6
        };

        let accent_color = if dark_mode {
            egui::Color32::from_rgb(152, 162, 255) // #7C8CF8
        } else {
            egui::Color32::from_rgb(94, 106, 210) // #6C5CE7
        };

        egui::Frame::NONE
            .fill(card_bg)
            .corner_radius(14.0)
            .inner_margin(egui::Margin::same(14))
            .stroke(egui::Stroke::NONE) // 无生硬描边
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    // Cute icon
                    ui.label(egui::RichText::new("🎮").size(24.0));

                    ui.add_space(8.0);

                    // Device info with cute styling
                    ui.vertical(|ui| {
                        // Title with model name if available
                        let title = if let Some(model) = get_device_model(device.vid, device.pid) {
                            model.to_string()
                        } else {
                            device.device_type.clone()
                        };

                        ui.label(
                            egui::RichText::new(&title)
                                .size(15.0)
                                .strong()
                                .color(accent_color),
                        );

                        // Subtitle with vendor and technical info
                        let mut info_parts = Vec::with_capacity(4);

                        if let Some(vendor) = get_vendor_name(device.vid) {
                            info_parts.push(vendor.to_string());
                        }

                        info_parts.push(format!("{} {}", t.slot_label(), device.user_index));
                        info_parts.push(format!("{:04X}:{:04X}", device.vid, device.pid));

                        ui.label(
                            egui::RichText::new(info_parts.join(" │ "))
                                .size(11.0)
                                .color(Theme::new(dark_mode).hint),
                        );
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let btn_text = if self.selected_device == Some((device.vid, device.pid)) {
                            t.hide_button()
                        } else {
                            t.device_settings_button()
                        };

                        let settings_btn = egui::Button::new(
                            egui::RichText::new(btn_text)
                                .size(12.0)
                                .color(Theme::new(dark_mode).on_emphasis),
                        )
                        .fill(Theme::new(dark_mode).accent)
                        .corner_radius(10.0)
                        .min_size(egui::vec2(0.0, 32.0));

                        if ui.add(settings_btn).clicked() {
                            if self.selected_device == Some((device.vid, device.pid)) {
                                self.selected_device = None;
                            } else {
                                self.selected_device = Some((device.vid, device.pid));
                            }
                        }

                        // Reactivation button
                        let device_key = (device.vid, device.pid);
                        let current_pref = self.get_preference_cached(device_key);
                        let is_activated = activated_devices.contains(&device_key);

                        // Show button only for RawInput API with activation
                        if current_pref == DeviceApiPreference::RawInput && is_activated {
                            ui.add_space(4.0);

                            let reactivate_btn = egui::Button::new(
                                egui::RichText::new(t.reactivate_button())
                                    .size(12.0)
                                    .color(Theme::new(dark_mode).on_emphasis),
                            )
                            .fill(Theme::new(dark_mode).good)
                            .corner_radius(10.0)
                            .min_size(egui::vec2(0.0, 32.0));

                            if ui.add(reactivate_btn).clicked() {
                                self.devices_to_reactivate.push(device_key);
                            }
                        }
                    });
                });

                // Expandable settings panel
                if self.selected_device == Some((device.vid, device.pid)) {
                    ui.add_space(12.0);

                    ui.add(egui::Separator::default().spacing(0.0));

                    ui.add_space(12.0);

                    self.render_xinput_settings(ui, device, dark_mode, t);
                }
            });
    }

    /// Renders XInput device settings panel.
    fn render_xinput_settings(
        &mut self,
        ui: &mut egui::Ui,
        device: &XInputDeviceInfo,
        dark_mode: bool,
        t: &CachedTranslations,
    ) {
        let panel_bg = if dark_mode {
            egui::Color32::from_rgb(35, 38, 54) // #232636
        } else {
            egui::Color32::from_rgb(230, 232, 242)
        };

        egui::Frame::NONE
            .fill(panel_bg)
            .corner_radius(12.0)
            .inner_margin(egui::Margin::symmetric(16, 14))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                // Horizontal layout for vibration and deadzone settings
                ui.horizontal(|ui| {
                    // Left panel - Vibration control
                    ui.vertical(|ui| {
                        ui.set_min_width(ui.available_width() * 0.48);

                        ui.label(
                            egui::RichText::new(t.vibration_control_title())
                                .size(15.0)
                                .strong()
                                .color(Theme::new(dark_mode).accent),
                        );
                        ui.add_space(10.0);

                        ui.horizontal(|ui| {
                            ui.add_sized(
                                egui::vec2(60.0, 20.0),
                                egui::Label::new(
                                    egui::RichText::new(t.left_motor_label())
                                        .size(13.0)
                                        .strong(),
                                ),
                            );
                            ui.add(
                                egui::Slider::new(&mut self.vibration_left, 0..=65535)
                                    .text(t.power_label())
                                    .show_value(true),
                            );
                        });

                        ui.add_space(2.0);

                        ui.horizontal(|ui| {
                            ui.add_sized(
                                egui::vec2(60.0, 20.0),
                                egui::Label::new(
                                    egui::RichText::new(t.right_motor_label())
                                        .size(13.0)
                                        .strong(),
                                ),
                            );
                            ui.add(
                                egui::Slider::new(&mut self.vibration_right, 0..=65535)
                                    .text(t.power_label())
                                    .show_value(true),
                            );
                        });

                        ui.add_space(8.0);

                        ui.horizontal(|ui| {
                            let test_btn = egui::Button::new(
                                egui::RichText::new(t.test_vibration_button())
                                    .color(Theme::new(dark_mode).on_emphasis),
                            )
                            .fill(Theme::new(dark_mode).good)
                            .corner_radius(10.0)
                            .min_size(egui::vec2(0.0, 32.0));

                            if ui.add(test_btn).clicked() {
                                self.test_vibration(device.user_index);
                            }

                            let stop_btn = egui::Button::new(
                                /* ★v5: 破坏性动作走深红 btn_danger + 白字 (4.7:1);
                                 * rose-400 浅底压黑字虽然能读, 但观感不像"危险" */
                                egui::RichText::new(t.stop_vibration_button())
                                    .color(egui::Color32::WHITE),
                            )
                            .fill(Theme::new(dark_mode).btn_danger)
                            .corner_radius(10.0)
                            .min_size(egui::vec2(0.0, 32.0));

                            if ui.add(stop_btn).clicked() {
                                self.stop_vibration(device.user_index);
                            }
                        });
                    });

                    ui.add_space(12.0);

                    // Right panel - Deadzone settings
                    ui.vertical(|ui| {
                        ui.set_min_width(ui.available_width());

                        ui.label(
                            egui::RichText::new(t.deadzone_settings_title())
                                .size(15.0)
                                .strong()
                                .color(Theme::new(dark_mode).accent),
                        );
                        ui.add_space(10.0);

                        ui.horizontal(|ui| {
                            ui.add_sized(
                                egui::vec2(60.0, 20.0),
                                egui::Label::new(
                                    egui::RichText::new(t.stick_label()).size(13.0).strong(),
                                ),
                            );
                            ui.add(
                                egui::Slider::new(&mut self.stick_deadzone, 0..=32767)
                                    .text(t.threshold_label())
                                    .show_value(true),
                            );
                        });

                        ui.add_space(2.0);

                        ui.horizontal(|ui| {
                            ui.add_sized(
                                egui::vec2(60.0, 20.0),
                                egui::Label::new(
                                    egui::RichText::new(t.trigger_label_short())
                                        .size(13.0)
                                        .strong(),
                                ),
                            );
                            ui.add(
                                egui::Slider::new(&mut self.trigger_threshold, 0..=255)
                                    .text(t.threshold_label())
                                    .show_value(true),
                            );
                        });
                    });
                });

                ui.add_space(10.0);

                // API preference section
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(t.preferred_api_label())
                            .size(14.0)
                            .strong()
                            .color(Theme::new(dark_mode).accent),
                    );

                    let device_key = (device.vid, device.pid);
                    let current_pref = self.get_preference_cached(device_key);

                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;

                        if ui
                            .add(egui::RadioButton::new(
                                current_pref == DeviceApiPreference::Auto,
                                t.api_auto(),
                            ))
                            .clicked()
                        {
                            self.device_api_preference
                                .insert(device_key, DeviceApiPreference::Auto);
                            self.changed_preferences
                                .insert(device_key, DeviceApiPreference::Auto);
                            self.clear_preference_cache();
                        }

                        if ui
                            .add(egui::RadioButton::new(
                                current_pref == DeviceApiPreference::XInput,
                                t.api_xinput(),
                            ))
                            .clicked()
                        {
                            self.device_api_preference
                                .insert(device_key, DeviceApiPreference::XInput);
                            self.changed_preferences
                                .insert(device_key, DeviceApiPreference::XInput);
                            self.clear_preference_cache();
                        }

                        if ui
                            .add(egui::RadioButton::new(
                                current_pref == DeviceApiPreference::RawInput,
                                t.api_rawinput(),
                            ))
                            .clicked()
                        {
                            self.device_api_preference
                                .insert(device_key, DeviceApiPreference::RawInput);
                            self.changed_preferences
                                .insert(device_key, DeviceApiPreference::RawInput);
                            self.clear_preference_cache();
                        }
                    });
                });
            });
    }

    /// Renders the HID devices section.
    fn render_hid_section(
        &mut self,
        ui: &mut egui::Ui,
        dark_mode: bool,
        t: &CachedTranslations,
        activated_devices: &std::collections::HashSet<(u16, u16)>,
    ) {
        let section_bg = if dark_mode {
            egui::Color32::from_rgb(26, 29, 37) // #151823
        } else {
            egui::Color32::from_rgb(244, 245, 250) // #F4F5FA
        };

        egui::Frame::NONE
            .fill(section_bg)
            .corner_radius(14.0)
            .inner_margin(egui::Margin::same(16))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());

                // Header with title and filter toggle
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(t.hid_devices_title())
                            .size(16.0)
                            .strong()
                            .color(Theme::new(dark_mode).accent),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // 过滤开关: 激活=成功绿, 未激活=中性灰
                        let filter_bg = if self.show_all_hid_devices {
                            Theme::new(dark_mode).good
                        } else { Theme::new(dark_mode).text_weak };

                        let filter_text = if self.show_all_hid_devices {
                            t.all_devices_filter()
                        } else {
                            t.game_devices_only_filter()
                        };

                        let filter_btn = egui::Button::new(
                            egui::RichText::new(filter_text)
                                .size(12.0)
                                .color(Theme::new(dark_mode).on_emphasis),
                        )
                        .fill(filter_bg)
                        .corner_radius(12.0)
                        .min_size(egui::vec2(0.0, 32.0));

                        if ui.add(filter_btn).clicked() {
                            self.show_all_hid_devices = !self.show_all_hid_devices;
                        }
                    });
                });

                ui.add_space(10.0);

                // Filter devices based on toggle state
                let filtered_devices: Vec<_> = if self.show_all_hid_devices {
                    self.hid_devices.clone()
                } else {
                    self.hid_devices
                        .iter()
                        .filter(|device| {
                            // Only show gaming devices (gamepads, joysticks)
                            // 包含 Game Controls 页(0x05)用法, 兼容国产手柄/方向盘/飞行摇杆
                            matches!(
                                (device.usage_page, device.usage),
                                (0x0001, 0x0004) | // Joystick
                                (0x0001, 0x0005) | // Gamepad
                                (0x0001, 0x0008) | // Multi-axis Controller
                                (0x0005, 0x0001) | // Game Controls: 3D Game Controller
                                (0x0005, 0x0004) | // Game Controls: Joystick
                                (0x0005, 0x0005)   // Game Controls: Game Pad
                            )
                        })
                        .cloned()
                        .collect()
                };

                if filtered_devices.is_empty() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(20.0);
                        ui.label(
                            egui::RichText::new("(｡•́︿•̀｡)")
                                .size(32.0)
                                .color(ui.style().visuals.weak_text_color()),
                        );
                        ui.add_space(8.0);
                        let empty_text = if self.show_all_hid_devices {
                            t.no_hid_devices_detected()
                        } else {
                            t.no_game_devices_detected()
                        };
                        ui.label(
                            egui::RichText::new(empty_text)
                                .size(14.0)
                                .color(ui.style().visuals.weak_text_color()),
                        );
                        ui.add_space(20.0);
                    });
                } else {
                    for device in filtered_devices {
                        self.render_hid_device(ui, &device, dark_mode, activated_devices, t);
                        ui.add_space(8.0);
                    }
                }
            });
    }

    /// Renders a single HID device card.
    fn render_hid_device(
        &mut self,
        ui: &mut egui::Ui,
        device: &HidDeviceInfo,
        dark_mode: bool,
        activated_devices: &std::collections::HashSet<(u16, u16)>,
        t: &CachedTranslations,
    ) {
        let card_bg = if dark_mode {
            egui::Color32::from_rgb(28, 31, 45) // #1C1F2D
        } else {
            egui::Color32::from_rgb(238, 239, 246) // #EEEFF6
        };

        let accent_color = if dark_mode {
            egui::Color32::from_rgb(152, 162, 255) // #7C8CF8
        } else {
            egui::Color32::from_rgb(94, 106, 210) // #6C5CE7
        };

        egui::Frame::NONE
            .fill(card_bg)
            .corner_radius(14.0)
            .inner_margin(egui::Margin::same(14))
            .stroke(egui::Stroke::NONE) // 无生硬描边
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    // Cute icon
                    ui.label(egui::RichText::new("🕹").size(24.0));

                    ui.add_space(8.0);

                    // Device info
                    ui.vertical(|ui| {
                        // Title with model name if available, otherwise device name
                        let title = if let Some(model) = get_device_model(device.vid, device.pid) {
                            model.to_string()
                        } else {
                            device.device_name.clone()
                        };

                        // Add device type tag
                        let device_type = get_hid_device_type(device.usage_page, device.usage);
                        let display_title = if !title.is_empty() {
                            format!("{} · {}", title, device_type)
                        } else {
                            device_type.to_string()
                        };

                        ui.label(
                            egui::RichText::new(&display_title)
                                .size(15.0)
                                .strong()
                                .color(accent_color),
                        );

                        // Subtitle with vendor and technical info
                        let mut info_parts = vec![];

                        if let Some(vendor) = get_vendor_name(device.vid) {
                            info_parts.push(vendor.to_string());
                        }

                        info_parts.push(format!("{:04X}:{:04X}", device.vid, device.pid));
                        info_parts.push(format!(
                            "Usage {:04X}:{:04X}",
                            device.usage_page, device.usage
                        ));

                        ui.label(
                            egui::RichText::new(info_parts.join(" │ "))
                                .size(11.0)
                                .color(Theme::new(dark_mode).hint),
                        );
                    });

                    // Reactivation button - always use right_to_left layout for consistent width
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let device_key = (device.vid, device.pid);
                        let is_activated = activated_devices.contains(&device_key);

                        if is_activated {
                            let reactivate_btn = egui::Button::new(
                                egui::RichText::new(t.reactivate_button())
                                    .size(12.0)
                                    .color(Theme::new(dark_mode).on_emphasis),
                            )
                            .fill(Theme::new(dark_mode).good)
                            .corner_radius(10.0)
                            .min_size(egui::vec2(0.0, 32.0));

                            if ui.add(reactivate_btn).clicked() {
                                self.devices_to_reactivate.push(device_key);
                            }
                        }
                    });
                });
            });
    }

    /// Tests vibration with given intensity.
    fn test_vibration(&mut self, user_index: u32) {
        /* ★R2.14: 直写马达 + 作废引擎缓存走 backend 透传 */
        crate::backend::BackendService::xinput_test_vibration_static(
            user_index,
            self.vibration_left,
            self.vibration_right,
        );
        self.vibration_test_until =
            Some(std::time::Instant::now() + std::time::Duration::from_secs(1));
    }

    /// Stops vibration for a specific device.
    fn stop_vibration(&mut self, user_index: u32) {
        crate::backend::BackendService::xinput_test_vibration_static(user_index, 0, 0);
        crate::backend::BackendService::xinput_invalidate_write_cache();
        self.vibration_test_until = None;
    }

    /// Stops all vibrations.
    fn stop_all_vibrations(&mut self) {
        for device in &self.xinput_devices {
            crate::backend::BackendService::xinput_test_vibration_static(device.user_index, 0, 0);
        }
        crate::backend::BackendService::xinput_invalidate_write_cache();
        self.vibration_test_until = None;
    }
}

/* ★v24.41 关闭即停: 震动测试进行中直接点 ✕ 关掉本弹窗时, 自动停表不会再跑
 * (render 不再被调用) —— 且引擎端 v24.41 起空闲期不再覆写 (0,0), 没有兜底会
 * 把马达留在测试档位。Drop 里补一次全停 (正常路径已停过, 重复写 0 无害)。 */
impl Drop for DeviceManagerDialog {
    fn drop(&mut self) {
        if self.vibration_test_until.is_some() {
            for device in &self.xinput_devices {
                crate::backend::BackendService::xinput_test_vibration_static(device.user_index, 0, 0);
            }
            crate::backend::BackendService::xinput_invalidate_write_cache();
        }
    }
}

impl crate::gui::SorahkGui {
    /// 设备管理弹窗的整段接线：懒创建 → 渲染 → 偏好落盘 → 设备重新激活。
    ///
    /// ★R2.19 从 `main_window` 抽出来：主版与简版都要"设备管理"，逻辑必须只有一份，
    /// 否则两边迟早走偏（简版曾经就因为少起一个线程而完全不震）。
    /// `slot` 由调用方持有（主版在 `SorahkGui::device_manager_dialog`，简版在 `LiteState`）。
    /// 返回 `true` = 用户请求关闭。
    pub(super) fn render_device_manager_dialog(
        &mut self,
        ctx: &egui::Context,
        slot: &mut Option<DeviceManagerDialog>,
    ) -> bool {
        if slot.is_none() {
            let mut dialog = DeviceManagerDialog::new();
            let prefs = self
                .backend
                .with_config(|c| c.device_api_preferences.clone());
            dialog.load_preferences(&prefs);
            dialog.refresh_devices();
            *slot = Some(dialog);
        }
        let Some(dialog) = slot.as_mut() else {
            return false;
        };

        let hid_baselines = self.backend.with_config(|c| c.hid_baselines.clone());
        let mut activated_devices =
            std::collections::HashSet::with_capacity(hid_baselines.len());
        for baseline in &hid_baselines {
            // device_id 形如 "VID:PID" 或 "VID:PID:Serial"
            if let Some(colon_pos) = baseline.device_id.find(':') {
                let vid_str = &baseline.device_id[..colon_pos];
                let remaining = &baseline.device_id[colon_pos + 1..];
                if let Some(second_colon) = remaining.find(':') {
                    let pid_str = &remaining[..second_colon];
                    if let (Ok(vid), Ok(pid)) = (
                        u16::from_str_radix(vid_str, 16),
                        u16::from_str_radix(pid_str, 16),
                    ) {
                        activated_devices.insert((vid, pid));
                    }
                } else if let (Ok(vid), Ok(pid)) = (
                    u16::from_str_radix(vid_str, 16),
                    u16::from_str_radix(remaining, 16),
                ) {
                    activated_devices.insert((vid, pid));
                }
            }
        }

        let should_close =
            dialog.render(ctx, self.dark_mode, &self.translations, &activated_devices);

        let changed_prefs = dialog.take_changed_preferences();
        if !changed_prefs.is_empty() {
            /* ★R2.14: 偏好写入走 backend (Save 落盘), 系统侧登记走 backend 透传 */
            let _ = self
                .backend
                .update_config(crate::ui_api::Commit::Save, |c| {
                    for (key, pref) in &changed_prefs {
                        c.device_api_preferences.insert(key.clone(), *pref);
                    }
                });
            for (key, pref) in changed_prefs {
                if let Some((vid, pid)) = key.split_once(':')
                    && let (Ok(vid_u16), Ok(pid_u16)) =
                        (u16::from_str_radix(vid, 16), u16::from_str_radix(pid, 16))
                {
                    self.backend.apply_device_api_preference(vid_u16, pid_u16, pref);
                }
            }
        }

        let devices_to_reactivate = dialog.take_devices_to_reactivate();
        if !devices_to_reactivate.is_empty() {
            let _ = self
                .backend
                .update_config(crate::ui_api::Commit::Save, |c| {
                    for (vid, pid) in &devices_to_reactivate {
                        let vid_pid_prefix = format!("{vid:04X}:{pid:04X}");
                        c.hid_baselines
                            .retain(|b| !b.device_id.starts_with(&vid_pid_prefix));
                    }
                });
            for (vid, pid) in devices_to_reactivate {
                self.backend.clear_device_baseline(vid, pid);
            }
            dialog.refresh_devices();
        }

        should_close
    }
}
