//! Common utility functions.
//!
//! Provides branch prediction hints and hash functions used across modules.

/// Marker function for cold code paths.
///
/// Used with branch prediction hints to inform the compiler about infrequently executed paths.
#[inline(always)]
#[cold]
pub fn cold() {}

/// Branch prediction hint for conditions expected to be false.
///
/// Helps the compiler optimize for the more common case where the condition is false.
///
/// # Example
/// ```
/// use sorahk::util::unlikely;
///
/// fn process_data(value: i32) -> Result<i32, &'static str> {
///     if unlikely(value < 0) {
///         return Err("negative value");
///     }
///     Ok(value * 2)
/// }
///
/// assert_eq!(process_data(5).unwrap(), 10);
/// assert!(process_data(-1).is_err());
/// ```
#[inline(always)]
pub fn unlikely(b: bool) -> bool {
    if b {
        cold()
    }
    b
}

/// Branch prediction hint for conditions expected to be true.
///
/// Helps the compiler optimize for the more common case where the condition is true.
///
/// # Example
/// ```
/// use sorahk::util::likely;
///
/// fn validate_input(value: i32) -> Option<i32> {
///     if likely(value >= 0 && value <= 100) {
///         return Some(value);
///     }
///     None
/// }
///
/// assert_eq!(validate_input(50), Some(50));
/// assert_eq!(validate_input(150), None);
/// ```
#[inline(always)]
pub fn likely(b: bool) -> bool {
    if !b {
        cold()
    }
    b
}

/// FNV-1a 32-bit hash constants.
pub mod fnv32 {
    /// Offset basis for FNV-1a 32-bit hash.
    pub const OFFSET_BASIS: u32 = 0x811c9dc5;
    /// Prime multiplier for FNV-1a 32-bit hash.
    pub const PRIME: u32 = 0x01000193;
}

/// FNV-1a 64-bit hash constants.
pub mod fnv64 {
    /// Offset basis for FNV-1a 64-bit hash.
    pub const OFFSET_BASIS: u64 = 0xcbf29ce484222325;
    /// Prime multiplier for FNV-1a 64-bit hash.
    pub const PRIME: u64 = 0x100000001b3;
}

/// Computes FNV-1a 32-bit hash.
///
/// Non-cryptographic hash function suitable for hash tables and checksums.
///
/// # Arguments
/// * `hash` - Current hash state
/// * `value` - Value to incorporate into hash
///
/// # Returns
/// Updated hash state
#[inline(always)]
pub fn fnv1a_hash_u32(mut hash: u32, value: u32) -> u32 {
    hash ^= value;
    hash.wrapping_mul(fnv32::PRIME)
}

/// Computes FNV-1a 64-bit hash.
///
/// Non-cryptographic hash function suitable for hash tables and checksums.
///
/// # Arguments
/// * `hash` - Current hash state
/// * `value` - Value to incorporate into hash
///
/// # Returns
/// Updated hash state
#[inline(always)]
pub fn fnv1a_hash_u64(mut hash: u64, value: u64) -> u64 {
    hash ^= value;
    hash.wrapping_mul(fnv64::PRIME)
}

/// Computes FNV-1a 64-bit hash for a byte sequence.
///
/// Processes each byte in the input using the FNV-1a algorithm.
///
/// # Arguments
/// * `hash` - Initial hash state
/// * `bytes` - Input bytes to hash
///
/// # Returns
/// Final hash state
#[inline(always)]
pub fn fnv1a_hash_bytes(mut hash: u64, bytes: &[u8]) -> u64 {
    for &byte in bytes {
        hash = fnv1a_hash_u64(hash, byte as u64);
    }
    hash
}

// ─── 绝对稳定化基础设施: 崩溃日志 + 受监督线程 ─────────────────────────────
// panic 策略为 unwind(见 Cargo.toml [profile.release] panic = "unwind"):
// 任何线程 panic 都不再杀死整个进程, 由这里记录日志并让线程安全退出/重启。

use std::any::Any;
use std::io::Write;

/// 崩溃日志文件路径: 与可执行文件同目录的 SorahkDFO_crash.log
pub fn crash_log_path() -> std::path::PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| std::path::PathBuf::from("."))
        .join("SorahkDFO_crash.log")
}

/// ★v24.31 日志轮转 (QKeyMapper 同款策略): 追加前若超过 max_bytes, 把
/// `name.log` → `name.1.log` → … → `name.<keep>.log` 依次移位, 最老的删除。
/// 调用方负责"写前轮转"; 失败一律静默 (日志轮转绝不能反过来弄崩业务)。
pub fn rotate_log_if_needed(path: &std::path::Path, max_bytes: u64, keep: usize) {
    let Ok(meta) = std::fs::metadata(path) else {
        return; // 文件还不存在
    };
    if meta.len() < max_bytes {
        return;
    }
    // 最老的先删: name.<keep>.log (stem 不含扩展名: SorahkDFO_vib.log → SorahkDFO_vib.1.log)
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "log".to_string());
    let dir = path.parent().map(|d| d.to_path_buf()).unwrap_or_default();
    let rotated = |i: usize| dir.join(format!("{stem}.{i}.log"));
    if keep > 0 {
        let _ = std::fs::remove_file(rotated(keep));
        for i in (1..keep).rev() {
            let _ = std::fs::rename(rotated(i), rotated(i + 1));
        }
        let _ = std::fs::rename(path, rotated(1));
    } else {
        let _ = std::fs::remove_file(path);
    }
}

/// 进程启动时刻 (崩溃诊断里算 uptime 用)。
static START_TIME: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

/// 追加一条异常日志(每次打开-追加-关闭, 不持有文件句柄, 可跨线程安全调用)。
/// ★v24.31: 写前轮转 (10MB × 5); 每条附带进程 uptime + 版本号, 崩溃现场更好定位。
pub fn crash_log(context: &str, detail: &str) {
    const CRASH_ROTATE_BYTES: u64 = 10 * 1024 * 1024;
    const CRASH_KEEP: usize = 5;
    rotate_log_if_needed(&crash_log_path(), CRASH_ROTATE_BYTES, CRASH_KEEP);

    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let thread = std::thread::current().name().unwrap_or("<unnamed>").to_string();
    let uptime = START_TIME
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_secs();
    let line = format!(
        "[{ts}] [thread:{thread}] [uptime:{uptime}s] [v:{}] [{context}] {detail}\n",
        /* ★v24.57 日志里的版本号与关于框/发行包同口径 (原来是 crate 版本 0.4.0,
         * 玩家报日志时根本对不上是哪一版, 排查全靠猜)。 */
        crate::update::APP_VERSION,
    );
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(crash_log_path())
    {
        let _ = f.write_all(line.as_bytes());
    }
    #[cfg(debug_assertions)]
    eprint!("{line}");
}

/// 把 panic 载荷转成可读字符串(绝不 panic)。
pub fn panic_payload_str(payload: &(dyn Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        s.to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "non-string panic payload".to_string()
    }
}

/// ★R2.12 (优化 7) 已放弃的后台线程 (连续 panic 超过上限, 进程仍存活但该功能已停)。
/// 界面据此提示「N 个后台功能已停止」并给出重启按钮, 不再只往 crash.log 写一行没人看。
static STOPPED_THREADS: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());

/// 重启入口: 线程名 → 可重新拉起该线程的闭包 (内部共享同一份用户闭包)。
type Restarter = std::sync::Arc<dyn Fn() + Send + Sync>;
static THREAD_RESTARTERS: std::sync::Mutex<Vec<(&'static str, Restarter)>> =
    std::sync::Mutex::new(Vec::new());

/// 当前已停止的后台功能名单 (空 = 全部正常)。
pub fn stopped_threads() -> Vec<&'static str> {
    lock_guard(&STOPPED_THREADS).clone()
}

/// 重启一个已放弃的后台线程。返回 true 表示找到了对应功能并已重新拉起。
pub fn restart_thread(name: &str) -> bool {
    let restarter = {
        let regs = lock_guard(&THREAD_RESTARTERS);
        regs.iter()
            .find(|(n, _)| *n == name)
            .map(|(_, r)| std::sync::Arc::clone(r))
    };
    let Some(r) = restarter else {
        return false;
    };
    lock_guard(&STOPPED_THREADS).retain(|n| *n != name);
    r();
    crash_log("SUPERVISOR_RESTART", &format!("按用户请求重启后台线程 {name}"));
    true
}

/// ★修复(退出驻留): GUI 保活线程的退出信号。
/// 窗口真正关闭时置 true，让 `ui-keepalive` 线程结束循环；进程启动时重置为
/// false，避免测试/重入场景残留上一次的退出状态。
pub static UI_KEEPALIVE_STOP: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// 受监督线程: panic 被捕获(日志由 main 里的全局 panic hook 统一记录),
/// 线程安全退出; 若闭包以 panic 结束则自动重启(最多 MAX 次), 进程永不死。
///
/// 闭包正常返回(Ok)表示该线程职责正常结束, 不重启。
///
/// ★R2.12 (优化 7): 放弃重启时不再"静默"—— 记 ERROR 日志 + 登记到
/// [`stopped_threads`], 界面侧边栏会亮一个「后台功能已停止」提示, 点一下即
/// [`restart_thread`] 重新拉起, 不用重启整个程序。
pub fn spawn_supervised<F>(name: &'static str, f: F)
where
    F: FnMut() + Send + 'static,
{
    let shared = std::sync::Arc::new(std::sync::Mutex::new(f));
    /* 登记重启入口 (只登记一次: 同名线程重复 spawn 时保留最初的闭包) */
    {
        let mut regs = lock_guard(&THREAD_RESTARTERS);
        if !regs.iter().any(|(n, _)| *n == name) {
            let body = std::sync::Arc::clone(&shared);
            regs.push((
                name,
                std::sync::Arc::new(move || {
                    let body = std::sync::Arc::clone(&body);
                    let _ = std::thread::Builder::new()
                        .name(name.to_string())
                        .spawn(move || supervise_loop(name, body));
                }),
            ));
        }
    }
    let _ = std::thread::Builder::new()
        .name(name.to_string())
        .spawn(move || supervise_loop(name, shared));
}

/// 受监督线程的执行体 (panic 捕获 + 有限次重启 + 放弃时上报)。
fn supervise_loop<F>(name: &'static str, body: std::sync::Arc<std::sync::Mutex<F>>)
where
    F: FnMut() + Send + 'static,
{
    const MAX_RESTARTS: u32 = 10;
    let mut restarts: u32 = 0;
    loop {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut f = lock_guard(&body);
            (*f)();
        }));
        if r.is_ok() {
            break; // 正常结束, 不再重启
        }
        restarts += 1;
        if restarts > MAX_RESTARTS {
            crash_log(
                "SUPERVISOR_GIVE_UP",
                &format!("{name} 连续 panic {MAX_RESTARTS} 次, 放弃重启(进程保持存活)"),
            );
            crate::vibration::vib_error(&format!(
                "[SUPERVISOR] {name} 连续崩溃 {MAX_RESTARTS} 次已停止 —— 界面可一键重启"
            ));
            let mut list = lock_guard(&STOPPED_THREADS);
            if !list.contains(&name) {
                list.push(name);
            }
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
}

/// 防中毒锁获取: 锁被其它线程 panic 弄脏时仍取出内部数据继续运行(降级而非 panic)。
pub fn lock_guard<T>(m: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    match m.lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    }
}

/// 防中毒读锁获取: 同上(RwLock)。
pub fn read_guard<T>(rw: &std::sync::RwLock<T>) -> std::sync::RwLockReadGuard<'_, T> {
    match rw.read() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    }
}

/// 防中毒写锁获取: 同上(RwLock)。
pub fn write_guard<T>(rw: &std::sync::RwLock<T>) -> std::sync::RwLockWriteGuard<'_, T> {
    match rw.write() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    }
}

/* ═══════════ ★v21.7d 组合键规范化 (去重 + 规范排序) ═══════════
 *
 * 用户要求: 同一按键不得重复 (上+上+空格 不允许); 顺序必须规范 (下+上+空格 → 上+下+空格)。
 * 规则: 修饰键 → 方向键 (上/下/左/右) → 手柄按键 → 手柄轴方向 → XInput 按键 → 其余按名。
 * 手柄多键 `GAMEPAD_<VID>_A+B` 会展开成带前缀的独立标签, 规范化后再合并回去。
 */

/// 组合键字符串 → 独立按键标签 (展开同一手柄的多键写法)。
pub fn key_combo_parts(combo: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut carry: Option<String> = None;
    for raw in combo.split('+') {
        let p = raw.trim();
        if p.is_empty() {
            continue;
        }
        let up = p.to_uppercase();
        let is_pad = up.starts_with("GAMEPAD_")
            || up.starts_with("JOYSTICK_")
            || up.starts_with("HID_");
        if is_pad {
            if let Some(idx) = p.rfind('_') {
                carry = Some(p[..idx].to_string());
            }
            out.push(p.to_string());
        } else if let Some(c) = &carry {
            out.push(format!("{c}_{p}"));
        } else {
            out.push(p.to_string());
        }
    }
    out
}

/// 标签列表 → 组合键字符串 (同一手柄多键合并回 `GAMEPAD_<VID>_A+B`)。
/// **保持输入顺序** (输入若已规范排序, 输出即规范序); 同手柄的按键就地并入同一组。
pub fn compact_key_combo(parts: &[String]) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut pad_pos: Vec<(String, usize)> = Vec::new();
    for p in parts {
        let up = p.to_uppercase();
        let is_pad =
            up.starts_with("GAMEPAD_") || up.starts_with("JOYSTICK_") || up.starts_with("HID_");
        if is_pad && let Some(idx) = p.rfind('_') {
            let (pref, btn) = (&p[..idx], &p[idx + 1..]);
            if let Some((_, oi)) = pad_pos.iter().find(|(x, _)| x.eq_ignore_ascii_case(pref)) {
                out[*oi].push('+');
                out[*oi].push_str(btn);
            } else {
                pad_pos.push((pref.to_string(), out.len()));
                out.push(format!("{pref}_{btn}"));
            }
            continue;
        }
        out.push(p.clone());
    }
    out.join("+")
}

/// 单个标签的规范排序键 (tier, 序号, 原名)。
fn combo_part_rank(part: &str) -> (u8, u32, String) {
    let u = part.to_uppercase();
    let m = match u.as_str() {
        "CTRL" | "LCTRL" | "RCTRL" => 0,
        "SHIFT" | "LSHIFT" | "RSHIFT" => 1,
        "ALT" | "LALT" | "RALT" => 2,
        "WIN" | "LWIN" | "RWIN" => 3,
        _ => 255,
    };
    if m != 255 {
        return (0, m, u);
    }
    let d = match u.as_str() {
        "UP" => 0,
        "DOWN" => 1,
        "LEFT" => 2,
        "RIGHT" => 3,
        _ => 255,
    };
    if d != 255 {
        return (1, d, u);
    }
    /* 语义手柄按键 ..._H<usage> */
    if let Some(pos) = u.rfind("_H")
        && let Ok(n) = u[pos + 2..].parse::<u32>()
    {
        return (2, n, u);
    }
    /* 语义手柄轴方向 ..._A<usage><L|R|U|D> */
    if let Some(pos) = u.rfind("_A") {
        let rest = &u[pos + 2..];
        if rest.len() >= 2 {
            let dir = rest.chars().next_back().unwrap_or('?');
            if let Ok(usage) = rest[..rest.len() - 1].parse::<u32>() {
                let dord = match dir {
                    'U' => 0,
                    'D' => 1,
                    'L' => 2,
                    'R' => 3,
                    _ => 9,
                };
                return (3, usage * 10 + dord, u);
            }
        }
    }
    /* XInput 名 ..._<BUTTON> */
    if let Some(pos) = u.rfind('_') {
        let rank = match &u[pos + 1..] {
            "A" => 0,
            "B" => 1,
            "X" => 2,
            "Y" => 3,
            "LB" => 4,
            "RB" => 5,
            "LT" => 6,
            "RT" => 7,
            "BACK" => 8,
            "START" => 9,
            "LS_CLICK" => 10,
            "RS_CLICK" => 11,
            "DPAD_UP" => 12,
            "DPAD_DOWN" => 13,
            "DPAD_LEFT" => 14,
            "DPAD_RIGHT" => 15,
            _ => 255,
        };
        if rank != 255 {
            return (4, rank, u);
        }
    }
    (9, 0, u)
}

/// 去重 (忽略大小写) + 规范排序。
pub fn normalize_combo_parts(parts: &[String]) -> Vec<String> {
    // ★v24.26 允许重复 (用户需求: ↓+Z+Z = 依次按 ↓+Z、再按 Z 的序列):
    // 大小写规范化成大写 (UP+up = 同一个键按两次, 保留两次), 稳定排序保持重复键的先后。
    // (v21.7d 的去重是追加语义时代的兜底; v24.18 换替换语义后, 重复不再有歧义。)
    let mut seen: Vec<String> = Vec::new();
    for p in parts {
        let p = p.trim().to_uppercase();
        if !p.is_empty() {
            seen.push(p);
        }
    }
    seen.sort_by_key(|p| combo_part_rank(p));
    seen
}

/// 组合键字符串 → 大小写规范化 + 稳定排序后的组合键字符串
/// (★v24.26 重复键保留; 不同键仍按规范序排列 —— v21.7d 的顺序要求保留)。
pub fn normalize_key_combo(combo: &str) -> String {
    compact_key_combo(&normalize_combo_parts(&key_combo_parts(combo)))
}

/// ★R2.16 托盘态: 把本进程的工作集还给系统。
///
/// 隐藏到托盘后调用一次, 不活跃页会被推到 standby list —— 任务管理器「内存」列
/// 立刻从两百多 MB 掉到几十 MB。**不改变私有提交**, 只是把物理页让出来。
///
/// 代价: 恢复窗口时首次访问要缺页调入 (一次性 100~300ms), 所以调用方必须
/// ① 等隐藏满 10 秒再调, ② 恢复瞬间绝不调, ③ 一次隐藏只调一次 (反复调会
/// 造成页面来回换入换出, 反而更慢)。
pub fn trim_working_set() {
    use windows::Win32::System::ProcessStatus::EmptyWorkingSet;
    use windows::Win32::System::Threading::GetCurrentProcess;
    /* SAFETY: `GetCurrentProcess` 返回伪句柄 (-1), 不需要也不能 CloseHandle;
     * `EmptyWorkingSet` 只作用于本进程的工作集, 不改变任何内存内容,
     * 失败也只是没收缩, 无副作用。 */
    let _ = unsafe { EmptyWorkingSet(GetCurrentProcess()) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_likely_unlikely() {
        assert!(likely(true));
        assert!(!likely(false));
        assert!(unlikely(true));
        assert!(!unlikely(false));
    }

    #[test]
    fn test_fnv1a_hash_u32() {
        let hash = fnv32::OFFSET_BASIS;
        let result = fnv1a_hash_u32(hash, 42);
        assert_ne!(result, hash);

        // Verify determinism
        let hash1 = fnv1a_hash_u32(fnv32::OFFSET_BASIS, 42);
        let hash2 = fnv1a_hash_u32(fnv32::OFFSET_BASIS, 42);
        assert_eq!(hash1, hash2);
    }

    #[test]
    fn test_fnv1a_hash_u64() {
        let hash = fnv64::OFFSET_BASIS;
        let result = fnv1a_hash_u64(hash, 42);
        assert_ne!(result, hash);

        // Verify determinism
        let hash1 = fnv1a_hash_u64(fnv64::OFFSET_BASIS, 42);
        let hash2 = fnv1a_hash_u64(fnv64::OFFSET_BASIS, 42);
        assert_eq!(hash1, hash2);
    }

    #[test]
    fn test_fnv1a_hash_bytes() {
        let hash = fnv64::OFFSET_BASIS;
        let data = b"test data";
        let result = fnv1a_hash_bytes(hash, data);
        assert_ne!(result, hash);

        // Verify determinism
        let hash1 = fnv1a_hash_bytes(fnv64::OFFSET_BASIS, data);
        let hash2 = fnv1a_hash_bytes(fnv64::OFFSET_BASIS, data);
        assert_eq!(hash1, hash2);

        // Verify different inputs produce different outputs
        let hash3 = fnv1a_hash_bytes(fnv64::OFFSET_BASIS, b"other data");
        assert_ne!(hash1, hash3);
    }

    /* ── ★v21.7d 组合键规范化 (用户实测要求) ── */

    #[test]
    fn combo_keeps_duplicate_keys_as_sequence() {
        // ★v24.26 (用户需求, 覆盖 v21.7d 的"不重复"): UP+UP = 先后两次实按;
        // 大小写规范化 (UP+up 是同一个键按两次), 顺序保持
        assert_eq!(normalize_key_combo("UP+UP+SPACE"), "UP+UP+SPACE");
        assert_eq!(normalize_key_combo("UP+up+SPACE"), "UP+UP+SPACE");
    }

    #[test]
    fn combo_sorts_directions_and_modifiers() {
        // 下+上+空格 → 上+下+空格 (方向键按 上/下/左/右 规范序)
        assert_eq!(normalize_key_combo("DOWN+UP+SPACE"), "UP+DOWN+SPACE");
        // 修饰键最前
        assert_eq!(normalize_key_combo("F6+CTRL"), "CTRL+F6");
        assert_eq!(normalize_key_combo("RIGHT+LEFT+ALT"), "ALT+LEFT+RIGHT");
    }

    #[test]
    fn combo_expands_and_recompacts_gamepad_multi_button() {
        let parts = key_combo_parts("GAMEPAD_045E_A+B");
        assert_eq!(parts, vec!["GAMEPAD_045E_A", "GAMEPAD_045E_B"]);
        assert_eq!(compact_key_combo(&parts), "GAMEPAD_045E_A+B");
        // 手柄按键在键盘键之前 (tier 2/4 < 9)
        assert_eq!(
            normalize_key_combo("SPACE+GAMEPAD_045E_A"),
            "GAMEPAD_045E_A+SPACE"
        );
    }

    #[test]
    fn combo_normalization_is_idempotent_and_safe() {
        for s in ["UP+DOWN+SPACE", "CTRL+F6", "GAMEPAD_045E_A+B", "SPACE", ""] {
            let once = normalize_key_combo(s);
            assert_eq!(normalize_key_combo(&once), once, "幂等: {s}");
        }
        assert_eq!(normalize_key_combo(""), "");
        assert_eq!(normalize_key_combo("   "), "");
    }

    /// ★v24.31 日志轮转: 超限移位 + 最老删除 + 未超限不动。
    #[test]
    fn rotate_log_shifts_and_drops_oldest() {
        let dir = std::env::temp_dir().join(format!("sorahk_rot_test_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let log = dir.join("t.log");
        let rotated = |i: usize| dir.join(format!("t.{i}.log"));

        // 预置: .1 与 .2 已存在 (模拟历史轮转), 主文件未超限 → 不动
        std::fs::write(rotated(1), b"old1").unwrap();
        std::fs::write(rotated(2), b"older2").unwrap();
        std::fs::write(&log, b"tiny").unwrap();
        rotate_log_if_needed(&log, 100, 3);
        assert!(log.exists() && std::fs::read(&log).unwrap() == b"tiny");
        assert!(rotated(1).exists() && rotated(2).exists());

        // 主文件超限 → 主→.1, 旧.1→.2, 旧.2→.3? keep=2 时旧 .2 被删
        std::fs::write(&log, vec![b'x'; 200]).unwrap();
        rotate_log_if_needed(&log, 100, 2);
        assert!(!log.exists(), "轮转后主文件应移走, 下次写入重建");
        assert_eq!(std::fs::read(rotated(1)).unwrap(), vec![b'x'; 200]);
        assert_eq!(std::fs::read(rotated(2)).unwrap(), b"old1");
        assert!(!rotated(3).exists(), "keep=2 时最老的 .2 之前的应被删");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
