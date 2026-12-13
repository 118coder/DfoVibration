//! 「监听方式」展开时才取设备列表；只发一个后台请求，热插拔时自动刷新。
use eframe::egui;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

type Devices = Vec<(String, String)>;
const REFRESH: Duration = Duration::from_secs(5);
const DEFAULT: &str = "系统默认输出设备（跟随系统切换）";

#[derive(Default)]
pub(super) struct DeviceList {
    devices: Devices,
    loading: Option<Receiver<Devices>>,
    last: Option<Instant>,
}

impl DeviceList {
    fn poll(&mut self, now: Instant) {
        let Some(rx) = &self.loading else { return };
        match rx.try_recv() {
            Ok(list) => self.devices = list,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => (), // 保留旧快照，5s 后再试。
        }
        self.loading = None;
        self.last = Some(now);
    }

    fn refresh(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        self.poll(now);
        if self.loading.is_some() || self.last.is_some_and(|t| now.duration_since(t) < REFRESH) {
            return;
        }
        self.last = Some(now);
        let (tx, rx) = mpsc::sync_channel(1);
        let ctx = ctx.clone();
        let started = std::thread::Builder::new()
            .name("audio-devices".into())
            .spawn(move || {
                let devices = crate::audio_haptics::list_render_devices();
                if tx.send(devices).is_ok() {
                    ctx.request_repaint();
                }
            });
        if started.is_ok() {
            self.loading = Some(rx);
        }
    }

    fn label(&self, current: &str) -> &str {
        if current.is_empty() {
            return DEFAULT;
        }
        if let Some((_, name)) = self.devices.iter().find(|(id, _)| id == current) {
            return name;
        }
        if self.loading.is_some() {
            "正在读取输出设备…"
        } else {
            "指定设备暂不可用"
        }
    }

    /// 用稳定 endpoint ID 做选择，刷新后即使列表重排也不误选。丢失项可明确切回默认。
    pub fn choose(&mut self, ui: &mut egui::Ui, current: &str) -> Option<String> {
        self.refresh(ui.ctx());
        let mut choice = None;
        egui::ComboBox::from_id_salt("audio_capture_device")
            .selected_text(self.label(current))
            .width(240.0)
            .show_ui(ui, |ui| {
                if ui.selectable_label(current.is_empty(), DEFAULT).clicked() && !current.is_empty()
                {
                    choice = Some(String::new());
                }
                for (id, name) in &self.devices {
                    if ui.selectable_label(id == current, name).clicked() && id != current {
                        choice = Some(id.clone());
                    }
                }
            });
        choice
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pending_or_failed_refresh_does_not_erase_the_last_choice() {
        let now = Instant::now();
        let (tx, rx) = mpsc::sync_channel(1);
        let mut cache = DeviceList {
            loading: Some(rx),
            ..Default::default()
        };
        cache.poll(now);
        assert!(cache.loading.is_some());
        assert_ne!(cache.label("missing"), DEFAULT);
        tx.send(vec![
            ("b".into(), "显示器".into()),
            ("a".into(), "耳机".into()),
        ])
        .unwrap();
        cache.poll(now);
        assert_eq!(cache.label("a"), "耳机");
        assert!(cache.loading.is_none());
        cache.loading = Some(mpsc::channel().1);
        cache.poll(now);
        assert!(cache.loading.is_none());
        assert_eq!(cache.label("b"), "显示器");
        assert_eq!(cache.label(""), DEFAULT);
        assert_ne!(cache.label("missing"), DEFAULT);
    }
}
