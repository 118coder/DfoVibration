//! 批量导出: 一次跑完"全部页面 × 明暗主题 + 全部弹窗 + 长页面分段滚动"。
//!
//! 这是给 UI 调整用的**总入口** —— 调完布局跑一条命令, 拿到一整个目录的 PNG,
//! 不用启动窗口、不用手动点、不依赖桌面会话。
//!
//! 用法:
//! ```text
//! sorahk.exe --headless-shots                   # 默认 work/headless_shots, 1180x760 深色
//! sorahk.exe --headless-shots=D:\shots --headless-size=1600x1000 --headless-ppp=2
//! sorahk.exe --headless-shots --headless-themes=dark,light
//! sorahk.exe --headless-shots=D:\shots --headless-cinema --headless-size=1060x1240
//! ```

use std::path::PathBuf;

use eframe::egui;

use crate::config::AppConfig;
use crate::gui::DialogForShot;
use crate::gui::headless::{HeadlessGui, HeadlessOptions, Shot};
use crate::gui::types::Page;

/// 导出清单配置。
#[derive(Debug, Clone)]
pub struct ShotPlan {
    pub opts: HeadlessOptions,
    /// 要导出哪些主题 (true = 深色)。
    pub themes: Vec<bool>,
    /// 要导出哪些页面。
    pub pages: Vec<Page>,
    /// 是否导出弹窗。
    pub dialogs: bool,
    /// 长页面 (震动/职业预设) 的分段滚动截图段数。
    pub scroll_steps: usize,
    /// ★R2.18 只导出**简版 (Lite)** 的界面 (两个页签 × 明暗 × 开关状态)。
    pub lite: bool,
    /// 单独导出完整版与 Lite 的 E 影音模式，不改默认截图清单。
    pub cinema: bool,
}

impl Default for ShotPlan {
    fn default() -> Self {
        Self {
            opts: HeadlessOptions::default(),
            themes: vec![true],
            pages: vec![
                Page::Gamepad,
                Page::Turbo,
                Page::Whitelist,
                Page::Vibration,
                Page::JobPresets,
                Page::AudioHaptics,
            ],
            dialogs: true,
            scroll_steps: 3,
            lite: false,
            cinema: false,
        }
    }
}

impl ShotPlan {
    /// 从命令行参数解析。
    ///
    /// 支持的开关 (都可省略, 省略即用默认):
    /// * `--headless-shots[=目录]`
    /// * `--headless-size=1440x900`
    /// * `--headless-ppp=1.0|2.0`
    /// * `--headless-themes=dark,light`
    /// * `--headless-scroll=3`  (0 = 不导分段滚动)
    /// * `--headless-no-dialogs`
    pub fn from_args(args: &[String]) -> Option<Self> {
        let mut plan = Self::default();
        let mut found = false;

        for arg in args {
            if let Some(v) = arg.strip_prefix("--headless-shots") {
                found = true;
                let dir = v.strip_prefix('=').unwrap_or("");
                if !dir.is_empty() {
                    plan.opts.out_dir = PathBuf::from(dir);
                }
            } else if let Some(v) = arg.strip_prefix("--headless-size=") {
                if let Some((w, h)) = v.split_once('x')
                    && let (Ok(w), Ok(h)) = (w.parse::<f32>(), h.parse::<f32>())
                    && w > 0.0
                    && h > 0.0
                {
                    plan.opts.width = w;
                    plan.opts.height = h;
                }
            } else if let Some(v) = arg.strip_prefix("--headless-ppp=") {
                if let Ok(ppp) = v.parse::<f32>()
                    && ppp > 0.0
                {
                    plan.opts.pixels_per_point = ppp;
                }
            } else if let Some(v) = arg.strip_prefix("--headless-themes=") {
                plan.themes = v
                    .split(',')
                    .filter_map(|t| match t.trim() {
                        "dark" | "深色" => Some(true),
                        "light" | "浅色" => Some(false),
                        _ => None,
                    })
                    .collect();
                if plan.themes.is_empty() {
                    plan.themes = vec![true];
                }
            } else if let Some(v) = arg.strip_prefix("--headless-scroll=") {
                plan.scroll_steps = v.parse::<usize>().unwrap_or(3);
            } else if arg == "--headless-cinema" {
                plan.cinema = true;
                found = true;
            } else if arg == "--headless-no-dialogs" {
                plan.dialogs = false;
            } else if let Some(v) = arg.strip_prefix("--headless-lite-shots") {
                /* ★R2.18 简版界面导出: 与主版同一套光栅化, 只换渲染入口。
                 * `--headless-lite-shots[=目录]`, 尺寸/主题/PPP 复用上面的开关。 */
                found = true;
                plan.lite = true;
                let dir = v.strip_prefix('=').unwrap_or("");
                if !dir.is_empty() {
                    plan.opts.out_dir = PathBuf::from(dir);
                }
            }
        }

        found.then_some(plan)
    }
}

/// 跑完整套导出, 返回全部截图。
pub fn run(plan: &ShotPlan, base_config: &AppConfig) -> anyhow::Result<Vec<Shot>> {
    if plan.cinema {
        return run_cinema(plan, base_config);
    }
    if plan.lite {
        return run_lite(plan, base_config);
    }
    let mut shots = Vec::new();

    for &dark in &plan.themes {
        let mut cfg = base_config.clone();
        cfg.dark_mode = dark;
        cfg.guide_seen = true;
        cfg.minimal_mode = false;
        cfg.classic_mode = false;
        // 震动页在两个导航项里; DFO 非玩家会被隐藏 → 截图固定按 DFO 玩家导出
        cfg.dfo_player = true;

        let mut app = HeadlessGui::new(cfg, plan.opts.clone())?;
        app.gui.skip_first_run_for_shot();
        // ★R2.2: 必须先跑一帧再灌纹理 —— `max_texture_side` 是随 RawInput 生效的,
        // 首帧之前 Context 还是默认 2048 上限, 而键盘 SVG 纹理 2240×840,
        // 直接 prewarm 会 panic ("maximum texture side is 2048"), 整批截图全丢。
        app.warmup(1);
        // SVG 纹理 (手柄/键盘图) 必须同步灌入: 无头没有后台线程往返
        app.prewarm_textures();

        let suffix = if dark { "dark" } else { "light" };

        for &page in &plan.pages {
            app.gui.set_page(page);
            // 切页后先跑 3 帧稳定 (滚动区域/动画/尺寸缓存都在首帧建立)
            let mut out = app.warmup(3);

            let name = format!("page-{}-{suffix}", page_slug(page));
            shots.push(app.headless.shot(&out, &name)?);

            // 长页面: 分段滚动 —— 每段滚一屏, 覆盖"完整滚动内容"。
            // 到底就停: 滚不动时渲染结果与上一段逐像素相同, 再导只是重复文件。
            if plan.scroll_steps > 0 && is_long_page(page) {
                let mut prev_hash = 0u64;
                for step in 1..=plan.scroll_steps {
                    let moved = scroll_page(&mut app);
                    out = app.warmup(2);

                    let rgb = app.headless.rasterize(&out);
                    let hash = fnv1a(&rgb);
                    if hash == prev_hash || !moved {
                        // 内容没动 = 已到底; 丢弃这一张
                        break;
                    }
                    prev_hash = hash;

                    let name = format!("page-{}-{suffix}-scroll{step}", page_slug(page));
                    shots.push(write_shot(&app, &out, &rgb, &name)?);
                }
                // 复位, 避免影响后续页面
                reset_scroll(&mut app);
            }
        }

        if plan.dialogs {
            // 弹窗都开在震动页上 (内容最满, 也最能看出遮挡关系)
            app.gui.set_page(Page::Vibration);
            app.warmup(2);

            for (dialog, slug) in [
                (DialogForShot::Settings, "dialog-settings"),
                (DialogForShot::About, "dialog-about"),
                (DialogForShot::Close, "dialog-close"),
            ] {
                app.gui.set_dialog(dialog, true);
                let out = app.warmup(3);
                shots.push(app.headless.shot(&out, &format!("{slug}-{suffix}"))?);
                app.gui.set_dialog(dialog, false);
                app.warmup(1);
            }
        }
    }

    Ok(shots)
}

/// 仅在内存预览后端切换模式，避免在用户的配置中留下截图用的参数。
fn run_cinema(plan: &ShotPlan, base_config: &AppConfig) -> anyhow::Result<Vec<Shot>> {
    use crate::gui::lite::{Density, LitePage, LiteState};
    use crate::state::audio_state::AUDIO_ALGO_E;

    let mut shots = Vec::new();
    for &dark in &plan.themes {
        let suffix = if dark { "dark" } else { "light" };
        let mut cfg = base_config.clone();
        cfg.dark_mode = dark;
        cfg.minimal_mode = false;
        cfg.classic_mode = false;
        cfg.audio_haptics.enabled = true;
        let mut app = HeadlessGui::new(cfg, plan.opts.clone())?;
        app.gui.skip_first_run_for_shot();
        app.gui.set_prewarmed_textures(None, None, dark);
        app.gui.backend.set_audio_algorithm_mode(AUDIO_ALGO_E);
        app.gui.set_page(Page::AudioHaptics);
        let out = app.warmup(4);
        shots.push(app.headless.shot(&out, &format!("full-cinema-{suffix}"))?);

        let mut st = LiteState::default();
        st.page = LitePage::Audio;
        st.density = Density::Pro;
        for _ in 0..3 {
            app.render_lite_once(&mut st);
        }
        let out = app.render_lite_once(&mut st);
        shots.push(app.headless.shot(&out, &format!("lite-cinema-{suffix}"))?);
    }
    Ok(shots)
}

/// ★R2.18 简版界面导出。
///
/// 导出 7 张 (× 明暗):
/// - 1000×760 (首屏): 关闭态 / 简单档 / 白名单空 / 白名单两条
/// - 1000×2400 (整页): 进阶档 / 全部档 —— 这两档的内容远在一屏之外,
///   必须给足高度才能验收"展开后到底长什么样"。
fn run_lite(plan: &ShotPlan, base_config: &AppConfig) -> anyhow::Result<Vec<Shot>> {
    use crate::gui::lite::{Density, LitePage, LiteState};

    let mut shots = Vec::new();
    for &dark in &plan.themes {
        let suffix = if dark { "dark" } else { "light" };

        // ── ① 关闭态 + 简单档 + 白名单 (一屏 760) ──
        let mut cfg = base_config.clone();
        /* ★R2.19: 与 `lite::run()` 走同一份默认值 (默认 B 模式),
         * 否则截图里显示 A、真机显示 B, 验收就成了假象。 */
        crate::gui::lite::apply_lite_defaults(&mut cfg);
        cfg.dark_mode = dark;
        cfg.guide_seen = true;
        cfg.audio_haptics.enabled = false;
        cfg.audio_haptics.whitelist_source = "custom".to_string();
        cfg.audio_haptics.whitelist_processes.clear();

        let mut app = HeadlessGui::new(cfg.clone(), plan.opts.clone())?;
        app.gui.skip_first_run_for_shot();
        app.warmup(1);
        let mut st = LiteState::default();

        for (page, slug) in [
            (LitePage::Audio, "lite-audio-off"),
            (LitePage::Whitelist, "lite-whitelist-empty"),
        ] {
            st.page = page;
            let mut out = app.render_lite_once(&mut st);
            for _ in 0..2 {
                out = app.render_lite_once(&mut st);
            }
            shots.push(app.headless.shot(&out, &format!("{slug}-{suffix}"))?);
        }

        // ── ② 开启态 · 简单档 + 白名单两条 (一屏 760) ──
        let mut cfg = base_config.clone();
        crate::gui::lite::apply_lite_defaults(&mut cfg);
        cfg.dark_mode = dark;
        cfg.guide_seen = true;
        cfg.audio_haptics.enabled = true;
        cfg.audio_haptics.whitelist_enabled = true;
        cfg.audio_haptics.whitelist_source = "custom".to_string();
        cfg.audio_haptics.whitelist_processes = vec![
            "dnf.exe".to_string(),
            "E:\\Games\\DFO\\DNF.exe".to_string(),
        ];

        let mut app = HeadlessGui::new(cfg.clone(), plan.opts.clone())?;
        app.gui.skip_first_run_for_shot();
        app.warmup(1);
        let mut st = LiteState::default();

        st.page = LitePage::Audio;
        st.density = Density::Simple;
        let mut out = app.render_lite_once(&mut st);
        for _ in 0..2 {
            out = app.render_lite_once(&mut st);
        }
        shots.push(app.headless.shot(&out, &format!("lite-audio-simple-{suffix}"))?);

        for (page, slug) in [
            (LitePage::Whitelist, "lite-whitelist-filled"),
            (LitePage::Settings, "lite-settings"),
        ] {
            st.page = page;
            let mut out = app.render_lite_once(&mut st);
            for _ in 0..2 {
                out = app.render_lite_once(&mut st);
            }
            shots.push(app.headless.shot(&out, &format!("{slug}-{suffix}"))?);
        }

        // ── ③ 进阶 / 全部 (整页 2400) ──
        let mut tall = plan.opts.clone();
        tall.height = 2400.0;
        let mut app = HeadlessGui::new(cfg, tall)?;
        app.gui.skip_first_run_for_shot();
        app.warmup(1);
        let mut st = LiteState::default();

        for (density, slug) in [
            (Density::Pro, "lite-audio-pro"),
            (Density::All, "lite-audio-all"),
        ] {
            st.page = LitePage::Audio;
            st.density = density;
            let mut out = app.render_lite_once(&mut st);
            for _ in 0..2 {
                out = app.render_lite_once(&mut st);
            }
            shots.push(app.headless.shot(&out, &format!("{slug}-{suffix}"))?);
        }
    }
    Ok(shots)
}

fn page_slug(page: Page) -> &'static str {
    match page {
        Page::Gamepad => "gamepad",
        Page::Turbo => "turbo",
        Page::Whitelist => "whitelist",
        Page::Vibration => "vibration",
        Page::JobPresets => "jobs",
        Page::AudioHaptics => "audio_haptics",
        Page::DfoSmart => "dfo_smart",
        Page::TriggerRumble => "trigger_rumble",
        Page::ForceFeedback => "force_feedback",
    }
}

fn is_long_page(page: Page) -> bool {
    matches!(page, Page::Vibration | Page::JobPresets | Page::AudioHaptics | Page::TriggerRumble | Page::ForceFeedback)
}

/// 让页面内的滚动区域滚一段, 返回**是否真的滚动了**。
///
/// egui 没有"编程式滚动某页面"的统一接口, 这里对整页发滚轮事件 —— 指针位置放在
/// 内容区中线, 滚轮会被最内层可滚动区域消费, 正是"整页往下翻"。
/// 返回 false = 已到底 (或页面不可滚), 调用方应停止继续导分段图。
fn scroll_page(app: &mut HeadlessGui) -> bool {
    let (w, h) = (app.headless.options().width, app.headless.options().height);
    let pos = egui::pos2(w * 0.5, h * 0.5);

    let out = app.render_once();
    let before_hash = fnv1a(&app.headless.rasterize(&out));

    app.headless
        .pending_events
        .push(egui::Event::PointerMoved(pos));
    app.headless.pending_events.push(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -(h * 0.75)),
        modifiers: egui::Modifiers::NONE,
    });
    let _ = app.render_once();

    let out = app.render_once();
    fnv1a(&app.headless.rasterize(&out)) != before_hash
}

/// 滚回顶部 (切页/换主题前复位, 保证每页都从同一位置开始)。
fn reset_scroll(app: &mut HeadlessGui) {
    let (w, h) = (app.headless.options().width, app.headless.options().height);
    let pos = egui::pos2(w * 0.5, h * 0.5);
    app.headless
        .pending_events
        .push(egui::Event::PointerMoved(pos));
    // 一次给足: 远大于任何页面的内容高度
    app.headless.pending_events.push(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, h * 100.0),
        modifiers: egui::Modifiers::NONE,
    });
    let _ = app.render_once();
    let _ = app.render_once();
}

/// 写一张截图 (复用已算好的像素, 避免重复光栅化)。
fn write_shot(
    app: &HeadlessGui,
    _out: &egui::FullOutput,
    rgb: &[u8],
    name: &str,
) -> anyhow::Result<Shot> {
    let opts = app.headless.options();
    let ppp = opts.pixels_per_point;
    let w = (opts.width * ppp).round().max(1.0) as u32;
    let h = (opts.height * ppp).round().max(1.0) as u32;
    std::fs::create_dir_all(&opts.out_dir)?;
    let path = opts.out_dir.join(format!("{name}.png"));
    crate::gui::headless::write_png(&path, w, h, rgb)?;
    Ok(Shot {
        name: name.to_string(),
        path,
        width: w,
        height: h,
    })
}

/// FNV-1a: 只要"内容有没有变"的快速判等, 不需要密码学强度。
fn fnv1a(data: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for &b in data {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}
