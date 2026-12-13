//! 音频只借用连发的前台探测结果；空名单沿用“不做限制”，非空不能因探测失败扩大音源。
use std::time::{Duration, Instant};

fn matches_entry(entry: &str, name: Option<&str>, path: Option<&str>) -> bool {
    let entry = entry.trim();
    if entry.is_empty() {
        return false;
    }
    if entry.contains(['/', '\\']) {
        if let Some(path) = path.filter(|p| !p.is_empty()) {
            // 路径都已知时，不因不同目录下有同名程序而放行。
            let normalize = |b: u8| {
                if b == b'/' {
                    b'\\'
                } else {
                    b.to_ascii_lowercase()
                }
            };
            return entry.bytes().map(normalize).eq(path.bytes().map(normalize));
        }
    }
    let file = entry.rsplit(['/', '\\']).next().unwrap_or(entry);
    !file.is_empty() && name.is_some_and(|n| n.eq_ignore_ascii_case(file))
}

#[derive(Default)]
pub(super) struct AllowList {
    simple: bool,
    previous: Vec<String>,
    last_hit: Option<(u32, Instant)>,
}

impl AllowList {
    // 切换到精细模式时必须同时作废简易模式留下的 PID 宽限。
    pub fn set_simple(&mut self, simple: bool) {
        if self.simple != simple {
            self.last_hit = None;
            self.simple = simple;
        }
    }

    /// 只用于非空名单；未知窗口只许短暂沿用刚命中的 PID，不转成全设备环回。
    pub fn target(
        &mut self,
        entries: &[String],
        pid: Option<u32>,
        name: Option<&str>,
        path: Option<&str>,
        now: Instant,
    ) -> Option<u32> {
        if entries != self.previous {
            self.last_hit = None;
            self.previous.clear();
            self.previous.extend_from_slice(entries);
        }
        if let Some(pid) = pid.filter(|&pid| pid != 0) {
            // R2.20 兼容：简易按文件名；精细在路径可用时禁止跨目录同名匹配。
            let name = name.or_else(|| path.and_then(|p| p.rsplit(['/', '\\']).next()));
            let match_path = if self.simple { None } else { path };
            if entries.iter().any(|e| matches_entry(e, name, match_path)) {
                self.last_hit = Some((pid, now));
                return Some(pid);
            }
            // 明确不匹配或换了进程，不能使用旧宽限。
            if name.is_some() || path.is_some() || self.last_hit.is_some_and(|(old, _)| old != pid)
            {
                self.last_hit = None;
            }
        }
        self.last_hit
            .filter(|(_, when)| now.saturating_duration_since(*when) < Duration::from_secs(3))
            .map(|(pid, _)| pid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn moved_game_matches_only_in_simple_mode_and_policy_change_clears_grace() {
        let mut gate = AllowList::default();
        let list = vec![r"E:\Games\Game.exe".to_string()];
        let moved = Some("D:/New/GAME.exe");
        let t = Instant::now();
        assert_eq!(gate.target(&list, Some(40), Some("GAME.exe"), moved, t), None);
        gate.set_simple(true);
        assert_eq!(gate.target(&list, Some(40), Some("GAME.exe"), moved, t), Some(40));
        assert_eq!(gate.target(&list, Some(41), None, moved, t), Some(41));
        gate.set_simple(false);
        assert_eq!(gate.target(&list, None, None, None, t), None);
        assert_eq!(gate.target(&list, Some(41), None, moved, t), None);
        gate.set_simple(true);
        assert_eq!(gate.target(&list, Some(42), Some("Other.exe"), None, t), None);
    }

    #[test]
    fn full_path_controls_when_known_and_falls_back_only_when_unavailable() {
        let entry = r"E:\Games\Game.exe";
        assert!(!matches_entry(
            entry,
            Some("Game.exe"),
            Some("D:/Other/Game.exe")
        ));
        assert!(matches_entry(
            entry,
            Some("Game.exe"),
            Some("e:/GAMES/game.exe")
        ));
        assert!(matches_entry(entry, Some("Game.exe"), None));
        assert!(matches_entry(
            "game.exe",
            Some("Game.exe"),
            Some("D:/Other/Game.exe")
        ));
    }

    #[test]
    fn unknown_foreground_never_creates_a_new_match_or_drops_a_matched_pid() {
        let mut gate = AllowList::default();
        let entries = vec!["game.exe".to_string()];
        let t = Instant::now();
        assert_eq!(gate.target(&entries, None, None, None, t), None);
        assert_eq!(
            gate.target(&entries, Some(7), Some("game.exe"), None, t),
            Some(7)
        );
        assert_eq!(
            gate.target(&entries, None, None, None, t + Duration::from_secs(1)),
            Some(7)
        );
        assert_eq!(
            gate.target(&entries, None, None, None, t + Duration::from_secs(3)),
            None
        );
        gate.target(&entries, Some(7), Some("game.exe"), None, t);
        assert_eq!(
            gate.target(&["other.exe".into()], None, None, None, t),
            None
        );
        gate.target(&entries, Some(7), Some("game.exe"), None, t);
        assert_eq!(gate.target(&entries, Some(9), None, None, t), None);
        assert_eq!(gate.target(&entries, None, None, None, t), None);
    }
}
