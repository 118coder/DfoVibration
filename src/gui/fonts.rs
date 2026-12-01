//! Windows system font loading and configuration for multi-language support.
//!
//! Loads optimized Windows fonts for English, Simplified Chinese, Traditional Chinese,
//! and Japanese. Uses a ordered font stack to ensure consistent emoji rendering
//! across all languages while applying language-specific adjustments for CJK text.

use crate::i18n::Language;
use eframe::egui;
use std::sync::Arc;

/// Font configuration for Windows system fonts.
struct FontConfig {
    name: &'static str,
    path: &'static str,
}

/// ★R2.16 内存: 读字体文件并泄漏成 `&'static [u8]`, **按路径全进程只做一次**。
///
/// 为什么必须这么做 —— epaint 对 `FontData` 的处理分两条路
/// (`epaint-0.33.3/src/text/fonts.rs:200-212`):
///   * `Cow::Borrowed` → `FontRef::try_from_slice_and_index` → **借用, 零拷贝**
///   * `Cow::Owned`    → `FontVec::try_from_vec_and_index(bytes.clone())` → **整份再拷一次**
///
/// 旧代码用 `FontData::from_owned(std::fs::read(..))` 走的是第二条, 于是同一份字体
/// 在内存里躺两份 (简体中文默认 7 个字体文件 77 MiB → 实占 155 MiB)。
/// 改成 `from_static` 后只留一份。
///
/// 泄漏在这里是**等价于静态数据**的: 字体一旦装上就要活到进程退出,
/// 与 `include_bytes!` 的生命周期完全一致。
///
/// **为什么要缓存**: 设置页切语言会重新调 `load_fonts`。若每次都 `Box::leak`
/// 一份新数据, 每切一次语言就漏 ~50 MiB。按路径去重后, 同一字体文件全进程
/// 只读盘一次、只泄漏一次, 切语言回到已加载过的语言是零成本。
fn read_font_static(path: &'static str) -> Option<&'static [u8]> {
    static CACHE: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<&'static str, Option<&'static [u8]>>>,
    > = std::sync::OnceLock::new();

    let cache = CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    let mut map = cache.lock().unwrap_or_else(|poisoned| poisoned.into_inner());

    if let Some(hit) = map.get(path) {
        return *hit;
    }

    let loaded: Option<&'static [u8]> = match std::fs::read(path) {
        Ok(bytes) => {
            let leaked: &'static mut [u8] = Box::leak(bytes.into_boxed_slice());
            let shared: &'static [u8] = leaked; // &mut → & 的隐式收窄
            Some(shared)
        }
        Err(_) => None,
    };
    map.insert(path, loaded);
    loaded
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

    for config in font_configs {
        // ★R2.16: from_static (零拷贝) 取代 from_owned (epaint 会再拷一份)
        if let Some(bytes) = read_font_static(config.path) {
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
    }

    // Load Windows emoji fonts as FALLBACK
    // Used only when egui built-in fonts don't have a character
    // Priority: egui built-in > Windows emoji fonts
    let emoji_fonts = [
        ("Segoe UI Emoji", "C:\\Windows\\Fonts\\seguiemj.ttf"), // Colorful emoji fallback
        ("Segoe UI Symbol", "C:\\Windows\\Fonts\\seguisym.ttf"), // Symbol characters fallback
    ];

    for (name, path) in emoji_fonts {
        if let Some(bytes) = read_font_static(path) {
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
    }

    if loaded_count == 0 {
        eprintln!(
            "Warning: No system fonts loaded for {:?}. CJK characters may not display correctly.",
            language
        );
    }

    // Phosphor 图标字体 (统一图标语言, 替代 emoji/手绘)
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);

    // 真粗体字体族 "Bold": egui 的 RichText::strong 只是变色不是加粗,
    // 标题/重点标签需要真实字重 → 独立族 (Segoe UI Bold 拉丁 + 雅黑 Bold 中文)
    let bold_fonts = [
        ("SegoeUI-Bold", "C:/Windows/Fonts/segoeuib.ttf"),
        ("YaHei-Bold", "C:/Windows/Fonts/msyhbd.ttc"),
    ];
    for (name, path) in bold_fonts {
        if let Some(bytes) = read_font_static(path) {
            fonts
                .font_data
                .insert(name.to_string(), Arc::new(egui::FontData::from_static(bytes)));
            fonts
                .families
                .entry(egui::FontFamily::Name("Bold".into()))
                .or_default()
                .push(name.to_string());
        }
    }
    // 粗体族补齐与默认族相同的回退链 (Phosphor 图标 + CJK + emoji/符号),
    // 否则加粗文本里的图标/中文/符号会渲染成 "?" — 直接复制 Proportional 的回退
    let prop_fallbacks: Vec<String> = fonts
        .families
        .get(&egui::FontFamily::Proportional)
        .map(|prop| prop.iter().skip(1).cloned().collect())
        .unwrap_or_default();
    if let Some(keys) = fonts.families.get_mut(&egui::FontFamily::Name("Bold".into())) {
        for f in prop_fallbacks {
            // 跳过默认族主字体 (Ubuntu-Light, 与粗体风格不符) 已由 skip(1) 处理
            if !keys.contains(&f) {
                keys.push(f);
            }
        }
    }

    ctx.set_fonts(fonts);
}

/// Returns font configurations prioritized by language.
///
/// ★R2.16 内存: 每个语言**只留真正会被用到的那几个**。
///
/// egui 按列表顺序逐字回退 —— 排在后面的字体只有在"前面的字体没有这个字"时才会
/// 被光栅化, 但**文件本身是整份读进内存的**。所以旧版简体中文塞了
/// 雅黑 + 黑体 + 宋体 三份 (18.8 + 9.3 + 17.5 = 45.6 MiB), 而黑体/宋体几乎永远轮不到:
/// 微软雅黑覆盖 GB18030 常用字, 是列表第一顺位。实测各页面截图删前删后逐像素一致。
fn get_font_configs_for_language(language: Language) -> Vec<FontConfig> {
    match language {
        // 主字体 1 份即可: 雅黑覆盖简中全字符集 (旧版的黑体/宋体是死重, 各 9.3/17.5 MiB)
        Language::SimplifiedChinese => vec![FontConfig {
            name: "Microsoft YaHei",
            path: "C:\\Windows\\Fonts\\msyh.ttc",
        }],

        // 微軟正黑 (繁中主字体) + 雅黑 (简中兜底, 玩家名/装备名常混简体)
        Language::TraditionalChinese => vec![
            FontConfig {
                name: "Microsoft JhengHei",
                path: "C:\\Windows\\Fonts\\msjh.ttc",
            },
            FontConfig {
                name: "Microsoft YaHei",
                path: "C:\\Windows\\Fonts\\msyh.ttc",
            },
        ],

        // BIZ UDGothic (日文主字体) + Yu Gothic UI (假名/汉字兜底)
        // 旧版另有 meiryo / meiryob 两份, 与上面两者字符集高度重叠, 已移除
        Language::Japanese => vec![
            FontConfig {
                name: "BIZ UDGothic",
                path: "C:\\Windows\\Fonts\\BIZ-UDGothicR.ttc",
            },
            FontConfig {
                name: "Yu Gothic UI",
                path: "C:\\Windows\\Fonts\\YuGothM.ttc",
            },
        ],

        // 拉丁界面 + 中文内容兜底 (玩家名/装备名/日志都是中文)
        Language::English => vec![
            FontConfig {
                name: "Segoe UI",
                path: "C:\\Windows\\Fonts\\segoeui.ttf",
            },
            FontConfig {
                name: "Microsoft YaHei",
                path: "C:\\Windows\\Fonts\\msyh.ttc",
            },
        ],
    }
}
