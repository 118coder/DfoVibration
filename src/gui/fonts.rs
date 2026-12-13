//! Windows system font loading and configuration for multi-language support.
//!
//! Loads optimized Windows fonts for English, Simplified Chinese, Traditional Chinese,
//! and Japanese. Uses a ordered font stack to ensure consistent emoji rendering
//! across all languages while applying language-specific adjustments for CJK text.
//!
//! ★R2.16 两条硬约束 (改动前请先读完):
//!
//! 1. 每个槽位只取首个可用字体，用静态借用，不让 egui 为每个上下文克隆整份字库。
//! 2. **但必须有候选链**。用户的 Windows 不一定装了同名同路径的字体 (实测中文系统的
//!    `BIZ-UDGothicR.ttc` 就不存在), 主字体缺失时要能自动落到同族的另一个字体上。
//!    两者不矛盾: 候选链是"第一个命中就停", 正常机器上仍然只加载 1 份。

use crate::i18n::Language;
use eframe::egui;
use std::sync::Arc;

/// 一个字体槽位: 注册名 + 候选文件 (按优先级)。
struct FontConfig {
    /// 注册到 egui 的字体名 (仅内部 ID, 不参与显示)。
    name: &'static str,
    /// 候选字体文件, 按优先级排列 —— **第一个"存在且能解析"的胜出**。
    candidates: &'static [&'static str],
}

/// Windows 系统字体按需调页。只允许本文件固定的系统候选，绝不把用户给出的可写文件映射为静态切片。
/// 字体的只读句柄保留到进程退出，允许系统以替换文件的方式升级，但不共享写入。
#[cfg(windows)]
fn map_system_font(path: &'static str) -> Option<&'static [u8]> {
    use std::os::windows::fs::OpenOptionsExt;
    use std::path::Path;
    const SHARE_READ_DELETE: u32 = 0x0001 | 0x0004;
    if Path::new(path).parent() != Some(Path::new(r"C:\Windows\Fonts")) {
        return None;
    }
    let file = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(SHARE_READ_DELETE)
        .open(path).ok()?;
    // SAFETY: 固定的系统字库，不接受配置路径。共享模式排除已存在/后续的写句柄；
    // 同一静态对象同时持有文件和只读视图。改名/按路径替换并不会改动已经打开的文件。
    let map = unsafe { memmap2::Mmap::map(&file) }.ok()?;
    if !font_is_parsable(&map) {
        return None;
    }
    let entry: &'static (std::fs::File, memmap2::Mmap) = Box::leak(Box::new((file, map)));
    Some(&entry.1[..])
}

/// epaint 的 FontData::from_static 借用即可，from_owned 则会再复制一份。
/// 可达的键限于下面固定的候选链；同路径只锁定一次，切语言和重开窗口都复用。
fn read_font_static(path: &'static str) -> Option<&'static [u8]> {
    static CACHE: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<&'static str, Option<&'static [u8]>>>,
    > = std::sync::OnceLock::new();
    let cache = CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    let mut fonts = cache.lock().unwrap_or_else(|p| p.into_inner());
    *fonts.entry(path).or_insert_with(|| {
        #[cfg(windows)]
        if let Some(mapped) = map_system_font(path) {
            return Some(mapped);
        }
        // 文件正在更新、映射失败或不支持映射时沿用原来的读盘方式。坏文件不进静态区。
        let bytes = std::fs::read(path).ok()?;
        if !font_is_parsable(&bytes) {
            crate::util::crash_log("FONTS", &format!("字体损坏或格式不支持，已跳过: {path}"));
            return None;
        }
        Some(Box::leak(bytes.into_boxed_slice()))
    })
}

/// ★R2.16 健壮性: 用 ab_glyph 预检字体字节 —— 与 epaint 内部用的是**同一个解析器**。
///
/// 为什么必须预检: epaint 解析失败时会直接
/// `panic!("Error parsing {name:?} TTF/OTF font file: {err}")`
/// (`epaint-0.33.3/src/text/fonts.rs:212`), 而 `set_fonts` 跑在 UI 线程上 ——
/// 一个损坏 / 半截下载 / 被换成别的东西的字体文件 = **启动即崩**。
/// 预检之后坏文件只会被跳过, 走候选链的下一项。
fn font_is_parsable(bytes: &[u8]) -> bool {
    // index 0 与 epaint 的默认行为一致 (FontData.index 默认 0, TTC 取第一个面)
    ab_glyph::FontRef::try_from_slice_and_index(bytes, 0).is_ok()
}

/// 按候选顺序取第一个"存在且能解析"的字体文件。
fn first_available(cfg: &FontConfig) -> Option<(&'static str, &'static [u8])> {
    for &path in cfg.candidates {
        let Some(bytes) = read_font_static(path) else {
            continue; // 文件不存在 —— 正常情况, 静默走下一项
        };
        return Some((path, bytes));
    }
    None
}

/// Loads Windows system fonts optimized for the selected language.
///
/// **Font loading strategy:**
/// 1. egui built-in fonts (default_fonts) - HIGHEST priority for UI consistency
/// 2. Language-specific CJK fonts - for Chinese/Japanese text
/// 3. Windows emoji fonts - fallback for characters not in built-in fonts
///
/// This ensures emoji from egui while maintaining full CJK support.
pub fn load_fonts(ctx: &egui::Context, language: Language) {
    let mut fonts = egui::FontDefinitions::default();
    let mut loaded_count = 0;

    // Load language-specific fonts - WITH y_offset for Japanese
    // Provide CJK character support
    let font_configs = get_font_configs_for_language(language);
    let cjk_y_offset = match language {
        Language::Japanese => 0.3,
        Language::English | Language::SimplifiedChinese | Language::TraditionalChinese => 0.0,
    };

    for config in &font_configs {
        let Some((used_path, bytes)) = first_available(config) else {
            /* 整个槽位的候选全灭 —— 这个语言的文字会显示成方框 (□□□)。
             * 必须写进崩溃日志: 本程序是 windows_subsystem = "windows",
             * eprintln 在用户机器上根本没人看得见。 */
            crate::util::crash_log(
                "FONTS",
                &format!(
                    "语言 {language:?} 的字体全部缺失 (候选 {:?}), 界面文字可能显示为方框",
                    config.candidates
                ),
            );
            continue;
        };
        if used_path != config.candidates[0] {
            // 主字体缺失但回退成功 —— 界面正常, 只是字形略有差别, 记一行便于排障
            crate::util::crash_log(
                "FONTS",
                &format!(
                    "主字体缺失, 已回退: {} → {used_path}",
                    config.candidates[0]
                ),
            );
        }

        // ★R2.16: from_static (零拷贝) 取代 from_owned (epaint 会再拷一份)
        let font_data = if cjk_y_offset != 0.0 {
            egui::FontData::from_static(bytes).tweak(egui::FontTweak {
                y_offset_factor: cjk_y_offset,
                ..Default::default()
            })
        } else {
            egui::FontData::from_static(bytes)
        };

        fonts
            .font_data
            .insert(config.name.to_string(), Arc::new(font_data));

        fonts
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default()
            .push(config.name.to_string());

        fonts
            .families
            .entry(egui::FontFamily::Monospace)
            .or_default()
            .push(config.name.to_string());

        loaded_count += 1;
    }

    // Load Windows emoji fonts as FALLBACK
    // Used only when egui built-in fonts don't have a character
    // Priority: egui built-in > Windows emoji fonts
    let emoji_fonts = [
        ("Segoe UI Emoji", "C:\\Windows\\Fonts\\seguiemj.ttf"), // Colorful emoji fallback
        ("Segoe UI Symbol", "C:\\Windows\\Fonts\\seguisym.ttf"), // Symbol characters fallback
    ];

    for (name, path) in emoji_fonts {
        // 这两个是**纯装饰**兜底 (🎮🌸✨ 之类): 缺失只影响图标显示, 不影响可读性,
        // 缺失时静默跳过。
        let Some(bytes) = read_font_static(path) else {
            continue;
        };
        fonts.font_data.insert(
            name.to_string(),
            Arc::new(egui::FontData::from_static(bytes)),
        );

        fonts
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default()
            .push(name.to_string()); // Append as fallback, not insert at front

        fonts
            .families
            .entry(egui::FontFamily::Monospace)
            .or_default()
            .push(name.to_string()); // Append as fallback, not insert at front
    }

    if loaded_count == 0 {
        crate::util::crash_log(
            "FONTS",
            &format!("语言 {language:?} 一个主字体都没加载到, CJK 字符会显示为方框"),
        );
    }

    // Phosphor 图标字体 (统一图标语言, 替代 emoji/手绘)
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);

    // 真粗体字体族 "Bold": egui 的 RichText::strong 只是变色不是加粗,
    // 标题/重点标签需要真实字重 → 独立族 (Segoe UI Bold 拉丁 + 雅黑 Bold 中文)
    let bold_family = egui::FontFamily::Name("Bold".into());
    let bold_fonts = [
        ("SegoeUI-Bold", "C:/Windows/Fonts/segoeuib.ttf"),
        ("YaHei-Bold", "C:/Windows/Fonts/msyhbd.ttc"),
    ];
    for (name, path) in bold_fonts {
        let Some(bytes) = read_font_static(path) else {
            continue;
        };
        fonts
            .font_data
            .insert(name.to_string(), Arc::new(egui::FontData::from_static(bytes)));
        fonts
            .families
            .entry(bold_family.clone())
            .or_default()
            .push(name.to_string());
    }
    // 粗体族补齐与默认族相同的回退链 (Phosphor 图标 + CJK + emoji/符号),
    // 否则加粗文本里的图标/中文/符号会渲染成 "?" — 直接复制 Proportional 的回退
    let prop_fallbacks: Vec<String> = fonts
        .families
        .get(&egui::FontFamily::Proportional)
        .map(|prop| prop.iter().skip(1).cloned().collect())
        .unwrap_or_default();
    if let Some(keys) = fonts.families.get_mut(&bold_family) {
        for f in prop_fallbacks {
            // 跳过默认族主字体 (Ubuntu-Light, 与粗体风格不符) 已由 skip(1) 处理
            if !keys.contains(&f) {
                keys.push(f);
            }
        }
    }

    /* ★R2.16 健壮性: 粗体族**绝不能是空绑定**。
     * epaint 在 `FontFamily::Name(..)` 没绑定任何字体时会
     * `panic!("FontFamily::{family:?} is not bound to any fonts")`
     * (`epaint-0.33.3/src/text/fonts.rs:809`)。界面上任何一处 `.strong()`
     * 标题都会走到粗体族 —— 两个粗体文件都加载不到, 就等于"能启动, 一画界面就崩"。
     * 兜底成 Proportional 的同一条链: 代价是粗体不再加粗, 但界面完全可用。 */
    if !fonts.families.contains_key(&bold_family) {
        let prop = fonts
            .families
            .get(&egui::FontFamily::Proportional)
            .cloned()
            .unwrap_or_default();
        if !prop.is_empty() {
            fonts.families.insert(bold_family, prop);
        }
        crate::util::crash_log(
            "FONTS",
            "粗体字体全部缺失, 已回退为常规字重 (界面仍可用)",
        );
    }

    ctx.set_fonts(fonts);
}

/// Returns font configurations prioritized by language.
///
/// ★R2.16 内存 + 健壮性: 每个语言**只留 1 个 CJK 槽位**, 但槽位内部是候选链。
///
/// 为什么要删掉旧版的黑体/宋体: egui 按列表顺序逐字回退 —— 排在后面的字体只有在
/// "前面的字体没有这个字"时才会被光栅化, 但**文件本身是整份读进内存的**。
/// 简中旧版塞了 雅黑 + 黑体 + 宋体 三份 (18.8 + 9.3 + 17.5 = 45.6 MiB),
/// 而雅黑覆盖 GB18030 常用字、是第一顺位, 后两个几乎永远轮不到。
///
/// 为什么要候选链: 用户机器上字体未必齐 (实测中文系统没有 `BIZ-UDGothicR.ttc`)。
/// 候选链是"第一个命中就停", 正常机器仍然只加载 1 份, 内存收益不受影响。
fn get_font_configs_for_language(language: Language) -> Vec<FontConfig> {
    match language {
        // 微软雅黑 (Vista+ 基础字体) → 黑体 → 宋体 (最老最保险的兜底)
        Language::SimplifiedChinese => vec![FontConfig {
            name: "Microsoft YaHei",
            candidates: &[
                "C:\\Windows\\Fonts\\msyh.ttc",
                "C:\\Windows\\Fonts\\simhei.ttf",
                "C:\\Windows\\Fonts\\simsun.ttc",
            ],
        }],

        // 微軟正黑 (繁中主字体) → 細明體 → 雅黑 (简中兜底, 玩家名/装备名常混简体)
        Language::TraditionalChinese => vec![
            FontConfig {
                name: "Microsoft JhengHei",
                candidates: &[
                    "C:\\Windows\\Fonts\\msjh.ttc",
                    "C:\\Windows\\Fonts\\mingliu.ttc",
                ],
            },
            FontConfig {
                name: "Microsoft YaHei",
                candidates: &[
                    "C:\\Windows\\Fonts\\msyh.ttc",
                    "C:\\Windows\\Fonts\\simsun.ttc",
                ],
            },
        ],

        // BIZ UDGothic (Win10+) → Yu Gothic (Win8.1+) → Meiryo → MS Gothic (最老)
        Language::Japanese => vec![FontConfig {
            name: "BIZ UDGothic",
            candidates: &[
                "C:\\Windows\\Fonts\\BIZ-UDGothicR.ttc",
                "C:\\Windows\\Fonts\\YuGothM.ttc",
                "C:\\Windows\\Fonts\\meiryo.ttc",
                "C:\\Windows\\Fonts\\msgothic.ttc",
            ],
        }],

        // 拉丁界面 (Segoe UI 是 Windows 基础字体) + 中文内容兜底
        Language::English => vec![
            FontConfig {
                name: "Segoe UI",
                candidates: &[
                    "C:\\Windows\\Fonts\\segoeui.ttf",
                    "C:\\Windows\\Fonts\\arial.ttf",
                ],
            },
            FontConfig {
                name: "Microsoft YaHei",
                candidates: &[
                    "C:\\Windows\\Fonts\\msyh.ttc",
                    "C:\\Windows\\Fonts\\simsun.ttc",
                ],
            },
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bad_fonts_are_rejected_and_language_changes_reuse_the_same_storage() {
        assert!(!font_is_parsable(&[]));
        assert!(!font_is_parsable(&[0; 256]));
        #[cfg(windows)]
        assert!(map_system_font("E:/user/fonts/test.ttf").is_none());
        for lang in [Language::SimplifiedChinese, Language::TraditionalChinese,
            Language::Japanese, Language::English] {
            for cfg in get_font_configs_for_language(lang) {
                if let Some((path, first)) = first_available(&cfg) {
                    assert!(font_is_parsable(first));
                    assert!(std::ptr::eq(first, read_font_static(path).unwrap()));
                }
            }
        }
    }
}
