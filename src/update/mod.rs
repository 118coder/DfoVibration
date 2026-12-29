//! ★v24.55 检查更新 —— 版本判定 / 更新清单解析 / 后台检查与下载。
//!
//! 设计约束 (Owner 需求):
//! 1. **不强制更新**: 实现里没有任何"必须更新才能用"的分支; 有新版本只驱动一个
//!    会自动淡出的小浮窗, 用户关掉就永不再提这个版本 (除非换版本或手动检查)。
//! 2. **发行包可选**: 基础引擎 (无音频震动, ~10MB) 与 完全版 (音频震动 + 后续全部
//!    MOD, ~49MB) 同时给出, 由用户点哪个下哪个 —— 不在后台偷偷替换 exe。
//! 3. **零新增运行时依赖**: HTTP 走系统 WinHTTP (`http` 子模块), JSON 用 serde_json
//!    (本就在依赖树内)。整个功能在无网环境下只会显示一句"检查失败", 不影响主功能。
//!
//! 清单源按顺序试, 第一个成功的赢 (见 [`sources`]):
//!   自定义地址 (Config.toml `[update] manifest_url`) → jsDelivr → raw.githubusercontent
//!   → GitHub Releases API。前两个面向国内可达性, 最后一个是"只要有 Release 就能用"。

pub mod http;
pub mod installer;
pub mod sha256;

use std::cmp::Ordering as CmpOrdering;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, anyhow, bail};
use serde_json::Value;

/// 本构建的发行版本号 (与 CI 产物名 / Release tag 必须一致)。
///
/// ⚠ 发版时**只改这一行** —— ★R2.12 (优化 1) 起 `.github/workflows/build-windows.yml`
/// 从本常量读取版本号生成产物名 (`DfoVibration-Sorahk_<APP_VERSION>.exe`),
/// 不再需要同步改 workflow 里写死的文件名。
/// 语义: ★R2.1 起版本系切换为 **R X.Y** (R2.0 稳定线的延续; 旧 24.x 线停止发版),
/// tag 去掉 `R` 后比较: 主版本按整数、次版本按小数位 (见 [`cmp_versions`])。
/// 次版本位数不设上限 —— `R2.11` / `R2.111` / `R2.1111` / `R2.1112` 都是合法档位,
/// 而 `R2.2` 永远晚于 `R2.11` 这类两位编号。
pub const APP_VERSION: &str = "R2.22";

/// ★R2.21 当前构建的产品版本 (与主程序/Lite 两个 bin 对应)。
/// 运行时由各自入口通过 [`set_edition`] 写入; 默认 Sorahk 以兼容任何忘记调用的路径。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edition {
    /// 完整版 (主程序 Sorahk, 全功能)
    Sorahk,
    /// Lite 音频震动版 (只有白名单 + 音频震动两页)
    Lite,
}

impl Edition {
    pub fn key(self) -> &'static str {
        match self { Edition::Sorahk => "sorahk", Edition::Lite => "lite" }
    }
    pub fn label(self) -> &'static str {
        match self { Edition::Sorahk => "完整版（Sorahk）", Edition::Lite => "Lite 音频震动版" }
    }
}

static CURRENT_EDITION: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// 入口装配时调用, 声明本 exe 是哪个版本。
pub fn set_edition(e: Edition) {
    CURRENT_EDITION.store(match e { Edition::Sorahk => 0, Edition::Lite => 1 }, Ordering::Relaxed);
}

/// 当前 exe 的版本 (默认 Sorahk)。
pub fn current_edition() -> Edition {
    match CURRENT_EDITION.load(Ordering::Relaxed) { 1 => Edition::Lite, _ => Edition::Sorahk }
}

/// 仓库 (清单源与下载地址都指向它)。
pub const REPO: &str = "118coder/DfoVibration";

/// 自动检查的节流窗口: 4 小时内不重复自动检查 (手动检查不受限)。
pub const AUTO_CHECK_INTERVAL_SECS: i64 = 4 * 3600;

/* ═════════════════════ 版本号 ═════════════════════ */

/// 把版本号切成「数字串」段 (`R2.1` / `v24.55` / `2.1-beta` 都能吃; 前导 v/V/r/R 剥掉)。
///
/// 段内保留原始数字串而不是落成整数: 次版本位数不设上限, `R2.1111` / `R2.1112`
/// 这类四位次版本号, 甚至更长的编号都能原样参与比较, 天然没有 `u64` 溢出与截断问题。
fn version_parts(v: &str) -> Vec<String> {
    v.trim()
        .trim_start_matches(['v', 'V', 'r', 'R'])
        .split(['.', '-', '_', '+'])
        .map(|seg| {
            let digits: String = seg.chars().take_while(|c| c.is_ascii_digit()).collect();
            if digits.is_empty() {
                "0".to_string()
            } else {
                digits
            }
        })
        .collect()
}

/// 无符号十进制数字串比较 (`011` 与 `11` 相等)。
fn cmp_num(x: &str, y: &str) -> CmpOrdering {
    let (x, y) = (x.trim_start_matches('0'), y.trim_start_matches('0'));
    match x.len().cmp(&y.len()) {
        CmpOrdering::Equal => x.cmp(y),
        o => o,
    }
}

/// 次版本「小数位」比较: 右侧补零到等长后按字符串比。
///
/// 也就是把 `.` 后面的数字当成小数: `11`(=.11) < `2`(=.20), `1111`(.1111)
/// 介于两者之间。这正是 R 系真正想要的代际顺序, 也对任意位数成立。
fn cmp_frac(x: &str, y: &str) -> CmpOrdering {
    let n = x.len().max(y.len());
    let mut a = String::from(x);
    let mut b = String::from(y);
    a.push_str(&"0".repeat(n - x.len()));
    b.push_str(&"0".repeat(n - y.len()));
    a.cmp(&b)
}

/// 逐段比较 (缺段补 `0`)。`frac_minor` 为真时第 2 段按小数位比, 其余段按整数比。
fn compare_parts(a: &[String], b: &[String], frac_minor: bool) -> CmpOrdering {
    for i in 0..a.len().max(b.len()) {
        let x = a.get(i).map(String::as_str).unwrap_or("0");
        let y = b.get(i).map(String::as_str).unwrap_or("0");
        let o = if frac_minor && i == 1 {
            cmp_frac(x, y)
        } else {
            cmp_num(x, y)
        };
        if o != CmpOrdering::Equal {
            return o;
        }
    }
    CmpOrdering::Equal
}

/// 版本串是否属于 R 系 (`R2.1` / `r2.1`; 前导 v/V 先剥掉再判)。
fn is_r_series(v: &str) -> bool {
    v.trim()
        .trim_start_matches(['v', 'V'])
        .starts_with(['r', 'R'])
}

/// 两个版本号的完整排序 (`a` 相对 `b`)。
///
/// 规则 (★R2.12 重写, 修 R2.11 交接 §4 记的「重版本号被判成旧版」隐患):
/// 1. **R 系内部**: 主版本按整数比, **次版本按小数位比** ——
///    `R2.0` `.0` < `R2.1` `.10` < `R2.11` `.11` < `R2.111` `.111` <
///    `R2.1111` `.1111` < `R2.1112` `.1112` < `R2.2` `.20`。
///    次版本位数不设上限, 所以 `R2.1111` / `R2.1112` 这种四位级编号能被正确识别;
///    同时 `R2.2` 永远比 `R2.11` / `R2.12` 新一代, 未来真发 R2.2 时老用户能收到提示。
/// 2. **R 系 vs 旧 24.x 数字系**: 主版本号不同 → R 系恒为新 (24.x 线已停发);
///    主版本号相同 (例如清单里漏写 R 前缀的 `2.11`) → 老实按数字段比,
///    免得一个手滑少写 `R` 就变成永远提示更新。
/// 3. 缺段补 0 (`R2` == `R2.0`), 段数更多时继续按整数比 (`R2.11.1` > `R2.11`)。
pub fn cmp_versions(a: &str, b: &str) -> CmpOrdering {
    let (ra, rb) = (is_r_series(a), is_r_series(b));
    let (pa, pb) = (version_parts(a), version_parts(b));
    let ord = compare_parts(&pa, &pb, ra || rb);
    if ra == rb {
        return ord;
    }
    if cmp_num(&pa[0], &pb[0]) == CmpOrdering::Equal {
        return ord;
    }
    if ra { CmpOrdering::Greater } else { CmpOrdering::Less }
}

/// `latest` 是否比 `current` 新。
///
/// ★R2.1 版本系切换的跨系规则在 [`cmp_versions`] 里统一处理。
pub fn is_newer(latest: &str, current: &str) -> bool {
    cmp_versions(latest, current) == CmpOrdering::Greater
}

/// 两个版本串是否指同一个版本 (写法差异 `R2.11` / `vR2.11` / `2.11` 视为相同)。
pub fn same_version(a: &str, b: &str) -> bool {
    cmp_versions(a, b) == CmpOrdering::Equal
}

#[cfg(test)]
mod version_tests {
    use super::*;

    #[test]
    fn r_series_comparison() {
        // 同系: R2.0 稳定版用户 → R2.1 提示更新
        assert!(is_newer("R2.1", "R2.0"));
        assert!(is_newer("R2.1", "r2.0"));
        assert!(!is_newer("R2.1", "R2.1"));
        assert!(!is_newer("R2.1", "R2.2"));
        assert!(is_newer("R2.2", "R2.1"));
        assert!(is_newer("R3.0", "R2.9"));
    }

    #[test]
    fn cross_series_r_beats_legacy_numeric() {
        // 跨系: R 系恒新于旧 24.x 数字系 (24.x 已停发)
        assert!(is_newer("R2.1", "24.61"));
        assert!(is_newer("R2.1", "24.59"));
        assert!(is_newer("R2.0", "24.61"), "R2.0 也新于 24.x (跨系规则)");
        assert!(!is_newer("24.62", "R2.1"), "旧系标签永远不算新");
    }

    /// ★R2.12: 次版本按小数位比较 —— `R2.2` 是新一代, 永远比 `R2.11` / `R2.12` 新。
    /// 修 R2.11 交接 §4 记录的「按段数值比较 11>2 会把 R2.2 判成旧版」。
    #[test]
    fn r_series_short_minor_is_a_newer_generation() {
        assert!(is_newer("R2.2", "R2.11"), "R2.2 应比 R2.11 新");
        assert!(is_newer("R2.2", "R2.12"), "R2.2 应比 R2.12 新");
        assert!(!is_newer("R2.11", "R2.2"));
        assert!(is_newer("R2.11", "R2.1"));
        assert!(is_newer("R2.12", "R2.11"));
        assert!(is_newer("R3.0", "R2.1111"), "跨主版本照旧按整数比");
    }

    /// ★R2.12: 次版本位数不设上限 —— `R2.111` / `R2.1111` / `R2.1112`
    /// 这些多位数档位必须能被识别, 且顺序与「小数位」一致:
    /// `.11` < `.111` < `.1111` < `.1112` < `.12` < `.2`。
    #[test]
    fn r_series_multi_digit_minor_levels() {
        assert!(is_newer("R2.111", "R2.11"));
        assert!(is_newer("R2.1111", "R2.111"));
        assert!(is_newer("R2.1112", "R2.1111"));
        assert!(!is_newer("R2.1111", "R2.1112"));
        assert!(is_newer("R2.1112", "R2.11"));
        assert!(is_newer("R2.12", "R2.1112"), "R2.12 (.12) 晚于 .1112");
        assert!(is_newer("R2.2", "R2.12"));
        // 小数位口径下 .1112 < .2, 所以 R2.2 仍是最新一代, 不会因四位编号被压住
        assert!(is_newer("R2.2", "R2.1112"));
        assert!(!is_newer("R2.1112", "R2.2"));
        // 超过 u64 的编号也不会溢出/截断
        assert!(is_newer("R2.99999999999999999999", "R2.9999999999999999999"));
        assert!(!is_newer("R2.9999999999999999999", "R2.99999999999999999999"));
    }

    /// 补零与写法差异视为同一版本 (`R2.11` == `R2.110` == `vR2.11` == `2.11`)。
    #[test]
    fn same_version_ignores_padding_and_prefix() {
        assert!(same_version("R2.11", "vR2.11"));
        assert!(same_version("R2.11", "2.11"), "漏写 R 前缀不该被当成候选更新");
        assert!(same_version("R2.11", "R2.110"));
        assert!(same_version("R2", "R2.0"));
        assert!(!same_version("R2.12", "R2.11"));
        assert!(!same_version("R2.1112", "R2.1111"));
        // 主版本相同但次版本不同 → 仍按数字段老实比, 不靠"R 系恒新"抢跑
        assert!(is_newer("R2.12", "2.11"));
        assert!(!is_newer("2.11", "R2.12"));
    }

    #[test]
    fn legacy_numeric_still_works() {
        assert!(is_newer("v24.60", "24.59"));
        assert!(is_newer("24.60.1", "24.60"));
        assert!(!is_newer("24.59", "24.60"));
    }

    /// ★R2.12 (优化 10): 失败退避必须单调递增且封顶 1 小时 ——
    /// 递增太慢等于没退避, 没有上限会让网络恢复后迟迟不重试。
    #[test]
    fn backoff_grows_then_caps_at_one_hour() {
        let seq: Vec<i64> = (1..=6).map(backoff_secs).collect();
        assert_eq!(seq, vec![60, 300, 900, 1800, 3600, 3600]);
        assert_eq!(backoff_secs(0), 60, "首次失败 1 分钟后重试");
        assert!(seq.windows(2).all(|w| w[1] >= w[0]), "退避时长不能倒退");
        assert!(*seq.last().unwrap() <= 3600, "退避上限 1 小时");
    }
}

/* ═════════════════════ 发行包 / 清单 ═════════════════════ */

/// 发行渠道: ★v24.60 起为**单包发行** (音频震动引擎内嵌, 无模型文件, 三变体合并),
/// Basic 仅保留用于兼容旧配置/旧清单, 不再会有资产被判为 Basic。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    /// 遗留渠道 (旧配置里 channel="basic" 仍能解析, 但不会有对应发行包)
    Basic,
    /// 完整版: 音频震动引擎内嵌, 开箱全功能 (唯一发行包)
    Full,
}

impl Channel {
    pub fn key(self) -> &'static str {
        match self {
            Channel::Basic => "basic",
            Channel::Full => "full",
        }
    }

    pub fn from_key(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "basic" | "slim" | "core" => Some(Channel::Basic),
            "full" | "embedded" | "mod" => Some(Channel::Full),
            _ => None,
        }
    }

    /// 渠道的默认展示名 (清单里给了 name 就用清单的)。
    pub fn default_label(self) -> &'static str {
        match self {
            Channel::Basic => "基础引擎（旧版遗留，已停发）",
            Channel::Full => "完整版（含音频震动，开箱全功能）",
        }
    }
}

/// 一个可下载的发行包。
#[derive(Debug, Clone)]
pub struct Package {
    pub channel: Channel,
    /// ★R2.21 这个包属于哪个产品版本 (完整版 / Lite)。
    pub edition: Edition,
    pub label: String,
    pub url: String,
    /// 字节数; 0 = 清单没给 (进度条走"未知总量"形态)
    pub size: u64,
    /// ★R2.12 (优化 10): 清单可选声明的 SHA256 (小写十六进制)。
    /// 有值就下载后强制校验, 不匹配直接删包报错 —— 将来做自动替换 exe 时的安全底线。
    pub sha256: Option<String>,
}

/// 一份更新清单 (自建 JSON 或 GitHub Release 归一后的结果)。
#[derive(Debug, Clone)]
pub struct Release {
    /// 归一后的版本号 (无 v 前缀), 如 `24.55`
    pub version: String,
    pub notes: String,
    /// 发布日期 (能取到就 `YYYY-MM-DD`, 否则空)
    pub published: String,
    pub packages: Vec<Package>,
}

impl Release {
    pub fn package(&self, ch: Channel) -> Option<&Package> {
        self.packages.iter().find(|p| p.channel == ch)
    }

    /// ★R2.21 按产品版本取包 (完整版 / Lite)。
    pub fn package_for(&self, ed: Edition) -> Option<&Package> {
        self.packages.iter().find(|p| p.edition == ed)
    }

    /// 按"渠道 + 版本"取包; 老清单没有 edition 时退回渠道匹配。
    pub fn package_ex(&self, ch: Channel, ed: Edition) -> Option<&Package> {
        self.packages
            .iter()
            .find(|p| p.channel == ch && p.edition == ed)
            .or_else(|| self.package(ch))
    }
}

/// ★R2.21 从资产/包文件名判断产品版本。
/// `DfoVibration-Lite_*` → Lite; 其余 (Sorahk/完全/音频等) → Sorahk 完整版。
fn classify_edition(name: &str) -> Edition {
    let n = name.to_lowercase();
    if n.contains("lite") || n.contains("简版") || n.contains("精简") {
        Edition::Lite
    } else {
        Edition::Sorahk
    }
}

/// 按文件名猜渠道 —— GitHub Release 的资产列表里没有渠道字段, 只能看名字。
/// ★v24.60 单包发行: 本项目的 exe 一律算 Full; 只有明确带"无音频/slim/basic"字样
/// 的旧资产才判 Basic (兼容历史 Release 的更新链路)。
fn classify_asset(name: &str) -> Option<Channel> {
    let n = name.to_lowercase();
    /* 历史包: 明确的无音频/slim 字样 */
    if n.contains("无音频") || n.contains("基础引擎") || n.contains("slim") || n.contains("basic") {
        return Some(Channel::Basic);
    }
    /* ★R2.21: Lite 版是有效发行包, 归到 Full 渠道再用 edition 区分
     * (旧代码不认 "lite" 字样 → 直接丢弃 → Lite 用户只能看到完整版)。 */
    if n.contains("lite") || n.contains("简版") || n.contains("精简") {
        return Some(Channel::Full);
    }
    /* ★v24.60: 本项目主 exe (单包) + 旧命名的完全/全内嵌/音频变体 */
    if n.contains("dfovibration-sorahk")
        || n.contains("sorahk-")
        || n.contains("完全")
        || n.contains("全内嵌")
        || n.contains("音频")
        || n.contains("embedded")
        || n.contains("full")
    {
        return Some(Channel::Full);
    }
    None
}

/// 解析更新清单。两种格式都吃:
/// - 自建 `update.json`: `{version, notes, published, packages:[{channel,name,url,size}]}`
/// - GitHub Releases API: `{tag_name, body, published_at, assets:[{name,browser_download_url,size}]}`
pub fn parse_release(body: &str) -> Result<Release> {
    let v: Value = serde_json::from_str(body).context("更新清单不是合法 JSON")?;
    if v.get("packages").is_some() || v.get("version").is_some() {
        parse_own_manifest(&v)
    } else if v.get("tag_name").is_some() {
        parse_github_release(&v)
    } else {
        bail!("无法识别的更新清单格式 (既没有 version 也没有 tag_name)")
    }
}

fn parse_own_manifest(v: &Value) -> Result<Release> {
    let version = v
        .get("version")
        .and_then(Value::as_str)
        .map(|s| s.trim().trim_start_matches(['v', 'V']).to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("清单缺少 version 字段"))?;
    let notes = v.get("notes").and_then(Value::as_str).unwrap_or("").to_string();
    let published = v
        .get("published")
        .and_then(Value::as_str)
        .unwrap_or("")
        .chars()
        .take(10)
        .collect::<String>();

    let mut packages = Vec::new();
    if let Some(list) = v.get("packages").and_then(Value::as_array) {
        for item in list {
            let Some(ch) = item
                .get("channel")
                .and_then(Value::as_str)
                .and_then(Channel::from_key)
            else {
                continue;
            };
            let Some(url) = item.get("url").and_then(Value::as_str) else {
                continue;
            };
            if url.trim().is_empty() {
                continue;
            }
            let label = item
                .get("name")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| ch.default_label().to_string());
            /* ★R2.21 清单可显式给 edition=lite/sorahk; 没给就从 name/url 猜 */
            let edition = item
                .get("edition")
                .and_then(Value::as_str)
                .and_then(|s| match s.trim().to_ascii_lowercase().as_str() {
                    "lite" => Some(Edition::Lite),
                    "sorahk" | "full" => Some(Edition::Sorahk),
                    _ => None,
                })
                .unwrap_or_else(|| classify_edition(&format!("{label} {}", url.trim())));
            packages.push(Package {
                channel: ch,
                edition,
                label,
                url: url.trim().to_string(),
                size: item.get("size").and_then(Value::as_u64).unwrap_or(0),
                sha256: item
                    .get("sha256")
                    .and_then(Value::as_str)
                    .and_then(sha256::normalize_expected),
            });
        }
    }
    Ok(Release {
        version,
        notes,
        published,
        packages,
    })
}

fn parse_github_release(v: &Value) -> Result<Release> {
    let tag = v
        .get("tag_name")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("Release 缺少 tag_name"))?;
    let version = tag.trim().trim_start_matches(['v', 'V']).to_string();
    if version.is_empty() {
        bail!("Release 的 tag_name 为空");
    }
    let notes = v.get("body").and_then(Value::as_str).unwrap_or("").to_string();
    let published = v
        .get("published_at")
        .and_then(Value::as_str)
        .unwrap_or("")
        .chars()
        .take(10)
        .collect::<String>();

    let mut packages: Vec<Package> = Vec::new();
    if let Some(assets) = v.get("assets").and_then(Value::as_array) {
        for asset in assets {
            let Some(name) = asset.get("name").and_then(Value::as_str) else {
                continue;
            };
            let Some(url) = asset.get("browser_download_url").and_then(Value::as_str) else {
                continue;
            };
            let Some(ch) = classify_asset(name) else {
                continue; /* SHA256SUMS.txt / 模型包之类的附件不算发行包 */
            };
            let edition = classify_edition(name);
            /* ★R2.21: 去重口径改为 (渠道,版本) —— 完整版与 Lite 同属 Full 渠道,
             * 旧逻辑"同渠道只认第一个"会把 Lite 包吞掉, 这正是 Lite 用户只能下完整版的根因。 */
            if packages.iter().any(|p| p.channel == ch && p.edition == edition) {
                continue;
            }
            packages.push(Package {
                channel: ch,
                edition,
                label: ch.default_label().to_string(),
                url: url.to_string(),
                size: asset.get("size").and_then(Value::as_u64).unwrap_or(0),
                /* GitHub Release 资产本身不带摘要; 若发布时把 SHA256SUMS.txt 一起传了,
                 * 下面 attempts_checksums 会补上 (R2.12 预留, 目前留 None 不阻塞下载) */
                sha256: None,
            });
        }
    }
    /* ★R2.21 固定顺序: 完整版在前、Lite 在后, 与界面三选项呈现一致 */
    packages.sort_by_key(|p| {
        let ed = match p.edition { Edition::Sorahk => 0, Edition::Lite => 1 };
        let ch = match p.channel { Channel::Full => 0, Channel::Basic => 1 };
        (ed, ch)
    });
    Ok(Release {
        version,
        notes,
        published,
        packages,
    })
}

/// 按顺序尝试的清单源。
pub fn sources(custom: &str) -> Vec<String> {
    let mut list = Vec::new();
    let custom = custom.trim();
    if !custom.is_empty() {
        list.push(custom.to_string());
    }
    list.push(format!(
        "https://cdn.jsdelivr.net/gh/{REPO}@main/update.json"
    ));
    list.push(format!(
        "https://raw.githubusercontent.com/{REPO}/main/update.json"
    ));
    list.push(format!("https://api.github.com/repos/{REPO}/releases/latest"));
    list
}

#[cfg(test)]
mod edition_tests {
    use super::*;

    #[test]
    fn lite_asset_is_recognized_as_full_channel_lite_edition() {
        assert_eq!(classify_asset("DfoVibration-Lite_R2.20.zip"), Some(Channel::Full));
        assert_eq!(classify_edition("DfoVibration-Lite_R2.20.zip"), Edition::Lite);
        assert_eq!(classify_edition("DfoVibration-Sorahk_R2.20.zip"), Edition::Sorahk);
    }

    #[test]
    fn github_release_keeps_both_sorahk_and_lite_packages() {
        let body = r#"{
            "tag_name": "R2.21",
            "assets": [
                {"name":"DfoVibration-Sorahk_R2.21.zip","browser_download_url":"https://x/sorahk.zip","size":100},
                {"name":"DfoVibration-Lite_R2.21.zip","browser_download_url":"https://x/lite.zip","size":50},
                {"name":"SHA256SUMS.txt","browser_download_url":"https://x/sums.txt","size":10}
            ]
        }"#;
        let rel = parse_release(body).unwrap();
        assert!(rel.package_for(Edition::Sorahk).is_some(), "完整版包丢了");
        assert!(rel.package_for(Edition::Lite).is_some(), "Lite 包被吞了 (旧 bug)");
        assert_eq!(rel.packages.len(), 2, "SHA256SUMS.txt 不该算发行包");
    }

    #[test]
    fn current_edition_defaults_to_sorahk() {
        assert_eq!(current_edition(), Edition::Sorahk);
    }
}

/* ═════════════════════ 路径与目录 ═════════════════════ */

pub fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn dir_writable(dir: &Path) -> bool {
    if std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(".sorahk_write_probe");
    match std::fs::write(&probe, b"1") {
        Ok(()) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// 下载落点: 用户配的目录 > exe 同级 `updates\` > `%TEMP%\SorahkDFO_updates`。
/// (exe 放在 Program Files 之类只读位置时自动退到临时目录, 不让下载直接失败)
pub fn resolve_download_dir(configured: &str) -> PathBuf {
    let configured = configured.trim();
    if !configured.is_empty() {
        let p = PathBuf::from(configured);
        if dir_writable(&p) {
            return p;
        }
    }
    let beside = exe_dir().join("updates");
    if dir_writable(&beside) {
        return beside;
    }
    std::env::temp_dir().join("SorahkDFO_updates")
}

/// 百分号解码 (GitHub 资产名里的中文是 %XX 转义, 直接当文件名会是一串码点)。
fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = &s[i + 1..i + 3];
            if let Ok(b) = u8::from_str_radix(hex, 16) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

/// 从下载地址取一个干净、可写的文件名。
pub fn file_name_for(pkg: &Package, version: &str) -> String {
    let raw = pkg
        .url
        .split(['?', '#'])
        .next()
        .unwrap_or(&pkg.url)
        .rsplit('/')
        .next()
        .map(percent_decode)
        .unwrap_or_default();
    let mut name: String = raw
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if (c as u32) < 0x20 => '_',
            c => c,
        })
        .collect();
    name = name.trim().to_string();
    if name.is_empty() || name == "." || name == ".." {
        name = format!("DfoVibration-Sorahk_v{version}_{}.zip", pkg.channel.key());
    }
    name
}

/* ═════════════════════ 状态容器 ═════════════════════ */

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Phase {
    /// 空闲 (可能已有上次结果)
    #[default]
    Idle,
    Checking,
    Downloading,
    /// 正在校验/落盘完成后由界面读取
    Downloaded,
    Failed,
}

/// 下载和版本检查是两件事。页面关闭或重新检查清单不能抹掉下载结果，
/// 也不能把磁盘上的旧包误认为新清单里的另一版本。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DownloadState {
    Running,
    Cancelling,
    Saved,
    Cancelled,
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct Download {
    pub version: String,
    pub package: Package,
    pub state: DownloadState,
}

/// 某一时刻的可视快照 (UI 每帧拷一份, 不持有锁)。
#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub phase: Phase,
    pub latest: Option<Release>,
    /// 失败原因 (人话, 直接显示)
    pub error: Option<String>,
    pub done: u64,
    pub total: u64,
    pub active: Option<Channel>,
    pub saved: Option<PathBuf>,
    pub download: Option<Download>,
    /// 成功的清单源 (诊断用, 界面上藏在悬停提示里)
    pub source: Option<String>,
    pub last_check_unix: i64,
    /// ★R2.12 (优化 10): 下次允许自动检查的时刻 (epoll ms 无关, 用 unix 秒)。
    /// 失败后指数退避, 避免断网/GitHub 抽风时每次启动都反复卡住检查线程。
    pub next_check_unix: i64,
}

impl Snapshot {
    fn start_download(&mut self, version: &str, pkg: &Package) -> bool {
        if matches!(self.phase, Phase::Checking | Phase::Downloading) {
            return false;
        }
        self.phase = Phase::Downloading;
        self.error = None;
        self.saved = None;
        self.done = 0;
        self.total = pkg.size;
        self.active = Some(pkg.channel);
        self.download = Some(Download {
            version: version.to_owned(),
            package: pkg.clone(),
            state: DownloadState::Running,
        });
        true
    }

    fn finish_download(&mut self, dest: PathBuf, result: Result<u64, String>, cancelled: bool) {
        let Some(task) = &mut self.download else { return };
        self.active = None;
        task.state = match result {
            Ok(bytes) => {
                // http 层已经校验并改名，不能把刚收到的取消当成已删除文件。
                self.phase = Phase::Downloaded;
                self.done = bytes;
                self.total = bytes;
                self.saved = Some(dest);
                DownloadState::Saved
            }
            Err(_) if cancelled => {
                self.phase = Phase::Idle;
                DownloadState::Cancelled
            }
            Err(error) => {
                self.phase = Phase::Failed;
                DownloadState::Failed(error)
            }
        };
    }

    pub fn upgrade_source(&self, edition: Edition) -> Option<(&std::path::Path, &str)> {
        let task = self.download.as_ref()?;
        if task.state != DownloadState::Saved || task.package.edition != edition {
            return None;
        }
        Some((self.saved.as_deref()?, &task.version))
    }
}

struct Inner {
    snap: Snapshot,
    cancel: Option<Arc<AtomicBool>>,
    /// ★R2.12 (优化 10): 连续失败次数 —— 决定退避时长, 成功一次即清零。
    fail_streak: u32,
}

/// 检查失败后的退避时长 (秒): 1min → 5min → 15min → 30min → 1h 封顶。
/// 断网时不再"每次启动都试一遍全套源", 但网络一旦恢复最多一小时就能自动重试。
fn backoff_secs(streak: u32) -> i64 {
    match streak {
        0 | 1 => 60,
        2 => 300,
        3 => 900,
        4 => 1800,
        _ => 3600,
    }
}

/// 检查更新管理器 —— 常驻 GUI 一侧, 状态放 `Arc<Mutex<..>>` 供后台线程回写。
pub struct UpdateManager {
    inner: Arc<Mutex<Inner>>,
}

fn lock(inner: &Arc<Mutex<Inner>>) -> MutexGuard<'_, Inner> {
    match inner.lock() {
        Ok(g) => g,
        /* 后台线程 panic 也只丢一次结果, 不该把整个界面拖死 */
        Err(poisoned) => poisoned.into_inner(),
    }
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

impl UpdateManager {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(Inner {
                snap: Snapshot::default(),
                cancel: None,
                fail_streak: 0,
            })),
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        lock(&self.inner).snap.clone()
    }

    /// ★R2.12 (优化 10): 现在是否**允许**自动检查 —— 同时受"4 小时节流"与
    /// "失败退避"约束。失败后不再每次启动都全套源重试一遍。
    pub fn auto_check_due(&self) -> bool {
        let snap = self.snapshot();
        auto_check_due(snap.last_check_unix) && now_unix() >= snap.next_check_unix
    }

    /// 后台检查。已有检查/下载在跑时直接返回 false。
    pub fn check(&self, custom_manifest: String) -> bool {
        {
            let mut inner = lock(&self.inner);
            if matches!(inner.snap.phase, Phase::Checking | Phase::Downloading) {
                return false;
            }
            inner.snap.phase = Phase::Checking;
            inner.snap.error = None;
        }
        let shared = Arc::clone(&self.inner);
        let spawned = std::thread::Builder::new()
            .name("update-check".into())
            .spawn(move || {
                let mut last_error = String::from("所有清单源都无法访问 (无网络/被拦截?)");
                for url in sources(&custom_manifest) {
                    match http::get_text(&url).and_then(|body| parse_release(&body)) {
                        Ok(rel) => {
                            let mut inner = lock(&shared);
                            inner.snap.phase = Phase::Idle;
                            inner.snap.latest = Some(rel);
                            inner.snap.source = Some(url);
                            inner.snap.error = None;
                            inner.snap.last_check_unix = now_unix();
                            /* ★R2.12 (优化 10): 成功即清零失败计数, 下次按正常 4 小时节流 */
                            inner.fail_streak = 0;
                            inner.snap.next_check_unix = now_unix() + AUTO_CHECK_INTERVAL_SECS;
                            crate::util::crash_log(
                                "update",
                                &format!("检查成功 (源 {} )", inner.snap.source.clone().unwrap_or_default()),
                            );
                            return;
                        }
                        Err(e) => {
                            last_error = format!("{url} → {e}");
                        }
                    }
                }
                let mut inner = lock(&shared);
                inner.snap.phase = Phase::Failed;
                inner.snap.error = Some(last_error.clone());
                /* ★R2.12 (优化 10): 失败按指数退避 (1min→1h), 避免断网时反复卡线程;
                 * 时间戳仍不推进 —— 网络恢复后下次启动会立刻重试。 */
                inner.fail_streak = inner.fail_streak.saturating_add(1);
                inner.snap.next_check_unix = now_unix() + backoff_secs(inner.fail_streak);
                let streak = inner.fail_streak;
                let wait = backoff_secs(streak);
                drop(inner);
                crate::util::crash_log(
                    "update",
                    &format!("检查失败 (第 {streak} 次, {wait}s 后重试): {last_error}"),
                );
            });
        if spawned.is_err() {
            let mut inner = lock(&self.inner);
            inner.snap.phase = Phase::Failed;
            inner.snap.error = Some("无法创建网络线程".to_string());
            return false;
        }
        true
    }

    /// 后台下载某个发行包到 `dir`。
    pub fn download(&self, version: String, pkg: Package, dir: PathBuf) -> bool {
        let cancel = {
            let mut inner = lock(&self.inner);
            if !inner.snap.start_download(&version, &pkg) {
                return false;
            }
            let cancel = Arc::new(AtomicBool::new(false));
            inner.cancel = Some(Arc::clone(&cancel));
            cancel
        };

        let shared = Arc::clone(&self.inner);
        let dest = dir.join(file_name_for(&pkg, &version));
        let spawned = std::thread::Builder::new()
            .name("update-download".into())
            .spawn(move || {
                /* ★R2.12 (优化 10): 清单声明了 sha256 就强制校验 (没有则照旧下载) */
                let result = http::download_verified(
                    &pkg.url,
                    &dest,
                    pkg.sha256.as_deref(),
                    &cancel,
                    |done, total| {
                        let mut inner = lock(&shared);
                        inner.snap.done = done;
                        if total > 0 {
                            inner.snap.total = total;
                        }
                    },
                );
                let cancelled = cancel.load(Ordering::Relaxed);
                let log = match &result {
                    Ok(n) => format!("下载完成: {} ({n} 字节)", dest.display()),
                    Err(e) => format!("下载失败 (cancelled={cancelled}): {e}"),
                };
                let mut inner = lock(&shared);
                inner.cancel = None;
                inner.snap.finish_download(dest, result.map_err(|e| e.to_string()), cancelled);
                drop(inner);
                crate::util::crash_log("update", &log);
            });
        if spawned.is_err() {
            let mut inner = lock(&self.inner);
            inner.snap.finish_download(PathBuf::new(), Err("无法创建下载线程".into()), false);
            inner.cancel = None;
            return false;
        }
        true
    }

    /// 点击后立刻显示“取消中”，直到下载线程真正结束才允许重试。
    pub fn cancel_download(&self) {
        let mut inner = lock(&self.inner);
        if let Some(c) = &inner.cancel {
            c.store(true, Ordering::Relaxed);
            if let Some(task) = &mut inner.snap.download {
                task.state = DownloadState::Cancelling;
            }
        }
    }

    /// 清掉失败态, 回到空闲 (关闭错误提示时用)。
    pub fn dismiss_error(&self) {
        let mut inner = lock(&self.inner);
        if inner.snap.phase == Phase::Failed {
            inner.snap.phase = Phase::Idle;
            inner.snap.error = None;
        }
    }
}

#[cfg(test)]
mod download_tests {
    use super::*;

    fn package() -> Package {
        Package {
            channel: Channel::Full,
            edition: Edition::Lite,
            label: "Lite".into(),
            url: "https://example.invalid/Lite.zip".into(),
            size: 100,
            sha256: None,
        }
    }

    #[test]
    fn reopening_and_rechecking_do_not_change_which_package_was_saved() {
        let manager = UpdateManager::new();
        let dest = PathBuf::from("updates/Lite.zip");
        {
            let mut inner = lock(&manager.inner);
            assert!(inner.snap.start_download("R2.23", &package()));
            inner.snap.done = 38;
        }
        assert!(!manager.check(String::new()));
        assert_eq!(manager.snapshot().done, 38);
        assert_eq!(manager.snapshot().download.unwrap().state, DownloadState::Running);
        let mut inner = lock(&manager.inner);
        inner.snap.finish_download(dest.clone(), Ok(100), false);
        for phase in [Phase::Downloaded, Phase::Checking, Phase::Idle, Phase::Failed] {
            inner.snap.phase = phase;
            assert_eq!(inner.snap.upgrade_source(Edition::Lite), Some((dest.as_path(), "R2.23")));
            assert!(inner.snap.upgrade_source(Edition::Sorahk).is_none());
        }
    }

    #[test]
    fn cancellation_is_not_a_network_failure_and_retry_resets_progress() {
        let manager = UpdateManager::new();
        {
            let mut inner = lock(&manager.inner);
            inner.snap.phase = Phase::Checking;
            assert!(!inner.snap.start_download("v1", &package()));
            inner.snap.phase = Phase::Idle;
            assert!(inner.snap.start_download("v1", &package()));
            assert!(!inner.snap.start_download("v2", &package()));
            inner.cancel = Some(Arc::new(AtomicBool::new(false)));
        }
        manager.cancel_download();
        let mut inner = lock(&manager.inner);
        assert!(inner.cancel.as_ref().unwrap().load(Ordering::Relaxed));
        let snap = &mut inner.snap;
        assert_eq!(snap.download.as_ref().unwrap().state, DownloadState::Cancelling);
        snap.finish_download(PathBuf::new(), Err("cancel".into()), true);
        assert_eq!(snap.download.as_ref().unwrap().state, DownloadState::Cancelled);
        assert!(snap.start_download("v1", &package()));
        snap.done = 81;
        snap.finish_download(PathBuf::new(), Err("中断".into()), false);
        assert_eq!(snap.download.as_ref().unwrap().state, DownloadState::Failed("中断".into()));
        assert!(snap.start_download("v2", &package()));
        assert_eq!(snap.done, 0);
        assert!(snap.saved.is_none());
        assert!(snap.error.is_none());
    }
}

impl Default for UpdateManager {
    fn default() -> Self {
        Self::new()
    }
}

/// 距上次成功检查是否已超过节流窗口。
pub fn auto_check_due(last_check_unix: i64) -> bool {
    if last_check_unix <= 0 {
        return true;
    }
    now_unix() - last_check_unix >= AUTO_CHECK_INTERVAL_SECS
}
