//! 同一设备/进程优先事件唤醒；不支持事件时重新创建客户端再用共享轮询。
//! 时钟只管调度，不拼合或删除 PCM。D 的 384 帧分块仍只由 DMode 决定。
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

/// 自动复位事件。先持有句柄再注册，注册失败时也能自动关闭。
struct Ready(OwnedHandle);
impl Ready {
    fn new() -> Result<Self, String> {
        // SAFETY: 不继承、自动复位、初值未触发、无名称。成功后唯一所有权转给 OwnedHandle。
        let raw = unsafe { CreateEventW(None, false, false, None) }
            .map_err(|e| format!("创建音频事件: {e}"))?;
        Ok(Self(unsafe { OwnedHandle::from_raw_handle(raw.0) }))
    }
    fn handle(&self) -> HANDLE {
        HANDLE(self.0.as_raw_handle())
    }
}

/// 空的事件通知不等于一次新的空采集周期，尤其不能紧跟 D 的非零块再发零。
/// 正常 10ms 设备搭配 8ms 分块时仍按绝对节拍判断缺包，不在每个包后重置计时器。
struct Clock {
    due: Instant,
    early_packet: bool,
    fast_wakes: u8,
    poll_only: bool,
}

impl Clock {
    fn new(now: Instant) -> Self {
        Self {
            due: now,
            early_packet: false,
            fast_wakes: 0,
            poll_only: false,
        }
    }

    /// true：交给原来的 PCM/空队列分支。false：这次只是重复唤醒。
    fn observe(&mut self, now: Instant, period: Duration, has_packet: bool) -> bool {
        if now < self.due {
            self.early_packet |= has_packet;
            return has_packet;
        }
        let behind = now >= self.due + period;
        let step = has_packet || !self.early_packet || behind;
        self.early_packet = false;
        self.due = if behind {
            now + period
        } else {
            self.due + period
        };
        self.fast_wakes = 0;
        step
    }

    /// 有积压先追，下一轮还会重验退出/音源/配置；上限防止异常驱动导致忙旋。
    fn wait(&mut self, ready: Option<&Ready>, queued: bool) {
        if self.fast_wakes >= 8 {
            self.fast_wakes = 0;
            std::thread::sleep(Duration::from_millis(1));
            return;
        }
        if queued {
            self.fast_wakes += 1;
            return;
        }
        let left = self.due.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return;
        }
        if let Some(event) = ready.filter(|_| !self.poll_only) {
            let ms = left
                .as_nanos()
                .div_ceil(1_000_000)
                .min(u32::MAX as u128 - 1) as u32;
            // SAFETY: 借用的事件活到等待返回；超时就主动读一包，兼容只注册成功却从不通知的驱动。
            match unsafe { WaitForSingleObject(event.handle(), ms) } {
                WAIT_OBJECT_0 => {
                    self.fast_wakes += 1;
                    return;
                }
                WAIT_TIMEOUT => return,
                _ => {
                    self.poll_only = true;
                    crate::vibration::vib_log("[AUDIO] 事件等待失败，本会话改按周期读取");
                }
            }
        }
        std::thread::sleep(self.due.saturating_duration_since(Instant::now()));
    }
}

// 声明顺序即释放顺序；Stop 后先释放服务/客户端，最后才归还事件句柄。
pub(super) struct Shared {
    pub capture: wasapi::AudioCaptureClient,
    audio: wasapi::AudioClient,
    ready: Option<Ready>,
    clock: Clock,
}

impl Drop for Shared {
    fn drop(&mut self) {
        let _ = self.audio.stop_stream();
    }
}

fn event_or_poll<T>(mut start: impl FnMut(bool) -> Result<T, String>) -> Result<T, String> {
    start(true)
        .or_else(|event| start(false).map_err(|poll| format!("事件模式: {event}; 轮询: {poll}")))
}

impl Shared {
    pub fn open(
        mut client: impl FnMut() -> Result<wasapi::AudioClient, String>,
        format: &wasapi::WaveFormat,
        autoconvert: bool,
        buffer_duration_hns: i64,
    ) -> Result<Self, String> {
        // 连客户端都拿不到时不重复枚举/激活。若是事件模式初始化失败，不能在已初始化的客户端上重试。
        let mut first = Some(client()?);
        event_or_poll(|events| {
            let ready = events.then(Ready::new).transpose()?;
            let mut audio = match first.take() {
                Some(c) => c,
                None => client()?,
            };
            let mode = if events {
                wasapi::StreamMode::EventsShared {
                    autoconvert,
                    buffer_duration_hns,
                }
            } else {
                wasapi::StreamMode::PollingShared {
                    autoconvert,
                    buffer_duration_hns,
                }
            };
            audio
                .initialize_client(format, wasapi::Direction::Capture, mode, None)
                .map_err(|e| format!("环回初始化: {e}"))?;
            if let Some(event) = &ready {
                // SAFETY: 已成功初始化为事件模式，尚未 Start，且 ready 晚于 audio 释放。
                unsafe { audio.as_iaudioclient().SetEventHandle(event.handle()) }
                    .map_err(|e| format!("注册音频事件: {e}"))?;
            }
            let capture = audio
                .get_audiocaptureclient()
                .map_err(|e| format!("ICaptureClient: {e}"))?;
            audio.start_stream().map_err(|e| format!("start: {e}"))?;
            Ok(Self {
                capture,
                audio,
                ready,
                clock: Clock::new(Instant::now()),
            })
        })
    }
    pub fn timing(&self) -> &'static str {
        if self.ready.is_some() {
            "事件唤醒"
        } else {
            "兼容轮询"
        }
    }
    pub fn observe(&mut self, period: Duration, packet: bool) -> bool {
        self.clock.observe(Instant::now(), period, packet)
    }
    pub fn wait(&mut self) {
        // 某些客户端只支持 GetBuffer：查询失败时仍按原有节拍读，错误交给下一次实际读取处理。
        let queued = matches!(self.capture.get_next_packet_size(), Ok(Some(n)) if n != 0);
        self.clock.wait(self.ready.as_ref(), queued);
    }
}

#[cfg(test)]
mod latency_probe;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fallback_stays_on_the_same_source_and_does_not_retry_on_success() {
        let mut calls = vec![];
        assert_eq!(
            event_or_poll(|event| {
                calls.push(event);
                if event {
                    Err("旧驱动".into())
                } else {
                    Ok(7)
                }
            }),
            Ok(7)
        );
        assert_eq!(calls, [true, false]);
        calls.clear();
        assert_eq!(
            event_or_poll(|event| {
                calls.push(event);
                Ok(3)
            }),
            Ok(3)
        );
        assert_eq!(calls, [true]);
        let error = event_or_poll::<()>(|event| Err(if event { "evt" } else { "normal" }.into()))
            .unwrap_err();
        assert!(error.contains("evt") && error.contains("normal"));
    }

    #[test]
    fn early_packets_never_inject_an_extra_idle_or_discard_audio() {
        let t = Instant::now();
        let mut clock = Clock::new(t);
        let p = Duration::from_millis(8);
        let mut step = |ms, has| clock.observe(t + Duration::from_millis(ms), p, has);
        assert!(step(0, true));
        assert!(!step(1, false));
        assert!(step(2, true));
        assert!(step(2, true));
        assert!(!step(8, false));
        assert!(step(16, false));
        assert!(step(19, true));
        assert!(step(40, false));
        assert!(!step(41, false));
        assert!(step(48, false));
    }

    #[test]
    fn ready_event_and_watchdog_do_not_need_a_sound_card() {
        let e = Ready::new().unwrap();
        let mut clock = Clock::new(Instant::now() + Duration::from_millis(200));
        unsafe { windows::Win32::System::Threading::SetEvent(e.handle()) }.unwrap();
        clock.wait(Some(&e), false);
        assert_eq!(clock.fast_wakes, 1);
        // 自动复位：同一通知不能触发第二次。
        assert_eq!(unsafe { WaitForSingleObject(e.handle(), 0) }, WAIT_TIMEOUT);
        for _ in 0..7 {
            clock.wait(None, true);
        }
        assert_eq!(clock.fast_wakes, 8);
        clock.wait(None, true);
        assert_eq!(clock.fast_wakes, 0);
    }
}
