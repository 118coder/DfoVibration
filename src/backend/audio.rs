//! ★R2.14 音频震动领域 (BackendService impl) + AudioHapState 只读遥测访问器。
//!
//! 遥测访问器放这里而不是 `state/audio_state.rs`：避免碰既有后端文件，
//! 且这些访问器只服务于快照/UI 读取 (Mutex<AudioTelemetry> 的容错读)。

use std::sync::atomic::Ordering::Relaxed;

use super::BackendService;
use crate::state::audio_state::{
    AudioHapState, AudioTelemetry, supports_audio_calibration,
};
use crate::ui_api::Commit;

/// 只有显式选择内置/首次访问模式才读默认表，恢复已有槽不经过这里。
fn builtin_audio_entry(p: &crate::audio_haptics::mapping::Preset) -> crate::config::AudioPresetConfig {
    let d_profile_id = crate::audio_haptics::mapping::xbox_profile_id_for_name(p.name).map(str::to_owned);
    crate::config::AudioPresetConfig {
        name: p.name.to_owned(),
        user_modified: false,
        schema_version: 1,
        master_gain_pct: p.master_gain_pct,
        low_gain_pct: p.low_gain_pct,
        high_gain_pct: p.high_gain_pct,
        cinema_low_gain_pct: crate::config::DEFAULT_CINEMA_LOW_GAIN_PCT,
        cinema_mid_gain_pct: crate::config::DEFAULT_CINEMA_MID_GAIN_PCT,
        cinema_high_gain_pct: crate::config::DEFAULT_CINEMA_HIGH_GAIN_PCT,
        punch_pct: p.punch_pct,
        mask_threshold: p.mask_threshold,
        adaptive_threshold: p.adaptive_threshold,
        auto_profile: p.auto_profile,
        music_mask_pct: p.music_mask_pct,
        quiet_mask: p.quiet_mask,
        rhythm_pct: p.rhythm_pct,
        texture_pct: p.texture_pct,
        attack_pct: p.attack_pct,
        release_pct: p.release_pct,
        dead_zone_pct: p.dead_zone_pct,
        map_max: p.map_max,
        dual_motor: p.dual_motor,
        vocal_only: p.vocal_only,
        bass_high_hz: p.bass_high_hz,
        vocal_low_hz: p.vocal_low_hz,
        vocal_high_hz: p.vocal_high_hz,
        d_profile_revision: if d_profile_id.is_some() { 1 } else { 0 },
        d_profile_id,
        ..Default::default()
    }
}

fn initialize_audio_mode(a: &mut crate::config::AudioHapticsConfig, mode: u8) {
    let p = &crate::audio_haptics::mapping::presets_for_mode(mode)[0];
    let entry = a.presets.iter().find(|entry| entry.name == p.name).cloned()
        .unwrap_or_else(|| builtin_audio_entry(p));
    entry.apply_to(a);
}

// ═══════════════════════════════════════════════════════════════════════
// AudioHapState 只读遥测访问器 (锁中毒容错；绝不在热路径使用 —— 仅 UI/快照)
// ═══════════════════════════════════════════════════════════════════════

impl AudioHapState {
    pub(super) fn telemetry_snapshot<R>(&self, f: impl FnOnce(&AudioTelemetry) -> R) -> R {
        let t = self
            .telemetry
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        f(&t)
    }

    pub fn telemetry_bands(&self) -> [f32; 5] {
        self.telemetry_snapshot(|t| t.bands)
    }
    pub fn telemetry_band_peak(&self) -> [f32; 5] {
        self.telemetry_snapshot(|t| t.band_peak)
    }
    pub fn telemetry_level(&self) -> (f32, f32) {
        self.telemetry_snapshot(|t| (t.level_l, t.level_r))
    }
    pub fn telemetry_mode(&self) -> u8 {
        self.telemetry_snapshot(|t| t.mode)
    }
    pub fn telemetry_noise_floor(&self) -> f32 {
        self.telemetry_snapshot(|t| t.noise_floor)
    }
    pub fn telemetry_transient(&self) -> f32 {
        self.telemetry_snapshot(|t| t.transient)
    }
    pub fn telemetry_threshold_eff(&self) -> f32 {
        self.telemetry_snapshot(|t| t.threshold_eff)
    }
    pub fn telemetry_wl_entries(&self) -> usize {
        self.telemetry_snapshot(|t| t.wl_entries)
    }
    pub fn telemetry_wl_source(&self) -> String {
        self.telemetry_snapshot(|t| t.wl_source.clone())
    }
    pub fn telemetry_wl_foreground(&self) -> String {
        self.telemetry_snapshot(|t| t.wl_foreground.clone())
    }
    pub fn telemetry_wl_matched(&self) -> bool {
        self.telemetry_snapshot(|t| t.wl_matched)
    }
    pub fn telemetry_wl_degraded(&self) -> bool {
        self.telemetry_snapshot(|t| t.wl_degraded)
    }
    pub fn telemetry_wl_error(&self) -> String {
        self.telemetry_snapshot(|t| t.wl_error.clone())
    }
    /// 状态码。
    pub fn status_code(&self) -> u8 {
        self.status.load(Relaxed)
    }
    /// 状态中文名 (audio_status_name 纯函数)。
    pub fn status_name(&self) -> &'static str {
        crate::state::audio_state::audio_status_name(self.status_code())
    }
}

// ═══════════════════════════════════════════════════════════════════════
// BackendService 音频领域方法
// ═══════════════════════════════════════════════════════════════════════

impl BackendService {
    /// 音频参数改动统一入口：改 `config.audio_haptics` → `apply_config` 镜像 →
    /// 配置文件去抖落盘 (单一写路径；高频滑杆安全，锁内只有原子写)。
    pub fn update_audio_config<R>(&self, f: impl FnOnce(&mut crate::config::AudioHapticsConfig) -> R) -> R {
        self.cfg.update_audio_debounced(|a| {
            let ret = f(a);
            a.capture_active_mode();
            // 与配置写入共用同一个锁，不能发布被另一 writer 超越的旧快照。
            self.app.audio_hap.apply_config(a);
            // ★音频反馈混合模式: 同步扳机输出线程读的三个原子量
            self.app.sync_trigger_audio_mix(a);
            ret
        })
    }

    /// ★R2.22 DFO智能震动引导「否」分支的默认联动：
    /// 打开音频震动 + 混合震动模式，混合震动参数（DLL 权重）默认 30%，
    /// 并持久化 `dfo_smart_mode = true`（跳过客户端版本询问标记同步置位）。
    pub fn apply_dfo_smart_defaults(&self) -> anyhow::Result<()> {
        self.update_audio_config(|a| {
            a.enabled = true;
            a.hybrid_enabled = true;
            a.dll_blend_pct = 30;
        });
        self.update_config(crate::ui_api::Commit::Save, |c| {
            c.dfo_smart_mode = true;
            c.vib_edition_asked = true;
        })?;
        Ok(())
    }

    /// 算法选择的唯一写入口：同步旧开关、模式键与该模式的参数快照。
    pub fn set_audio_algorithm_mode(&self, mode: u8) {
        let changed = self.cfg.update_config(&self.app, Commit::Memory, |c| {
            let changed = c.audio_haptics.switch_mode(mode, initialize_audio_mode);
            if changed {
                self.app.audio_hap.apply_config(&c.audio_haptics);
            }
            changed
        }).unwrap_or(false);
        if changed {
            // 先置脏，写盘失败仍有调度线程/退出兜底；同模式无任何副作用。
            self.cfg.mark_cfg_dirty();
            if let Err(e) = self.cfg.save_config_only_now() {
                crate::vibration::vib_error(&format!("[AUDIO] 模式记忆保存失败: {e}"));
            }
        }
    }

    /// ★R2.25 DFO 混合震动开关 + DLL 接收强度 % 的唯一写入口。
    /// 同一把配置锁内改双字段并 apply_config（推到输出仲裁），随后落盘。
    pub fn set_hybrid_mode(&self, enabled: bool, dll_blend_pct: u32) {
        let changed = self.cfg.update_config(&self.app, Commit::Memory, |c| {
            let a = &mut c.audio_haptics;
            let pct = dll_blend_pct.clamp(0, 100);
            let changed = a.hybrid_enabled != enabled || a.dll_blend_pct != pct;
            a.hybrid_enabled = enabled;
            a.dll_blend_pct = pct;
            if changed {
                self.app.audio_hap.apply_config(a);
            }
            changed
        }).unwrap_or(false);
        if changed {
            self.cfg.mark_cfg_dirty();
            if let Err(e) = self.cfg.save_config_only_now() {
                crate::vibration::vib_error(&format!("[AUDIO] 混合震动设置保存失败: {e}"));
            }
        }
    }

    /// 应用校准建议 (旧 audio_page.rs:412-417 语义：写 mask_threshold + 落盘)。
    pub fn audio_apply_calib(&self) -> anyhow::Result<u32> {
        let value = self.cfg.update_config(&self.app, Commit::Memory, |c| {
            let a = &mut c.audio_haptics;
            let value = self.app.audio_hap.calib_result.swap(0, Relaxed);
            if value == 0 || !supports_audio_calibration(a.resolved_mode()) { return 0; }
            a.mask_threshold = value;
            a.capture_active_mode();
            self.app.audio_hap.apply_config(a);
            value
        })?;
        if value != 0 {
            self.cfg.mark_cfg_dirty();
            self.cfg.save_config_only_now()?;
        }
        Ok(value)
    }

    // ── 音频专属白名单 (与连发 process_whitelist 独立) ───────────────────

    /// 自定义白名单条目整表替换 (Commit::Save；旧白名单页保存语义)。
    pub fn audio_whitelist_set(&self, entries: Vec<String>) -> anyhow::Result<()> {
        self.update_config(Commit::Save, |c| {
            c.audio_haptics.whitelist_processes = entries;
        })?;
        Ok(())
    }

    /// 追加条目。
    pub fn audio_whitelist_add(&self, process: &str) -> anyhow::Result<()> {
        self.update_config(Commit::Save, |c| {
            let list = &mut c.audio_haptics.whitelist_processes;
            if !list.iter().any(|p| p == process) {
                list.push(process.to_string());
            }
        })?;
        Ok(())
    }

    /// 移除条目。
    pub fn audio_whitelist_remove(&self, process: &str) -> anyhow::Result<()> {
        self.update_config(Commit::Save, |c| {
            c.audio_haptics.whitelist_processes.retain(|p| p != process);
        })?;
        Ok(())
    }

    /// 清空 + 关自定义来源 (切回 "macro" = 复用连发白名单)。
    pub fn audio_whitelist_clear(&self) -> anyhow::Result<()> {
        self.update_config(Commit::Save, |c| {
            c.audio_haptics.whitelist_processes.clear();
            c.audio_haptics.whitelist_source = "macro".to_string();
        })?;
        Ok(())
    }

    /// ★R2.18 简版白名单的唯一写入口：**整表替换 + 强制切成 custom 来源**。
    ///
    /// 为什么不直接复用 `audio_whitelist_set`：那个只改列表、不改来源。而
    /// `whitelist_source` 默认是 `"macro"`（音频引擎读完整版的连发名单），
    /// 于是"在简版里加了名单却一点效果都没有"—— 这正是最容易踩的坑。
    /// 这里一次性把两件事做完，保证「看到的名单 == 生效的名单」。
    ///
    /// 另外：写入非空名单时顺带把总开关打开（`whitelist_enabled`），
    /// 否则用户在完整版关过过滤、简版加了名单照样不生效，又是一次"加了没用"。
    pub fn audio_whitelist_commit(&self, entries: Vec<String>) -> anyhow::Result<()> {
        self.update_config(Commit::Save, |c| {
            c.audio_haptics.whitelist_source = "custom".to_string();
            c.audio_haptics.whitelist_processes = entries.clone();
            if !entries.is_empty() {
                c.audio_haptics.whitelist_enabled = true;
            }
        })?;
        Ok(())
    }

    // ── 音频预设 ────────────────────────────────────────────────────────

    /// 应用自定义音频预设 (index 指向 config.audio_haptics.presets；逐项写回)。
    pub fn apply_audio_preset(&self, index: usize) -> anyhow::Result<bool> {
        let preset = self.cfg.with_config(|c| {
            c.audio_haptics
                .presets
                .get(index)
                .map(|p| p.clone())
        });
        let Some(p) = preset else { return Ok(false) };
        self.apply_audio_preset_entry(&p)?;
        Ok(true)
    }

    /// 当前参数存为自定义预设 (同名覆盖；只拷引擎参数子集，不嵌套)。
    pub fn save_audio_preset(&self, name: &str) -> anyhow::Result<()> {
        self.cfg.update_config(&self.app, Commit::Save, |c| {
            c.audio_haptics.capture_active_mode();
            let snapshot = crate::config::AudioPresetConfig::from_audio(&c.audio_haptics, name);
            match c
                .audio_haptics
                .presets
                .iter_mut()
                .find(|p| p.name == name)
            {
                Some(p) => *p = snapshot,
                None => c.audio_haptics.presets.push(snapshot),
            }
        })?;
        Ok(())
    }

    /// 删除自定义音频预设。
    pub fn delete_audio_preset(&self, index: usize) -> anyhow::Result<()> {
        self.cfg.update_config(&self.app, Commit::Save, |c| {
            if index < c.audio_haptics.presets.len() {
                c.audio_haptics.presets.remove(index);
            }
        })?;
        Ok(())
    }

    // ── ★R2.14 B 阶段: 音频页 GUI 所需的补充 API ────────────────────────

    /// 按当前模式查内置表，与首次初始化和界面保持一致。
    pub fn audio_builtin_presets(&self) -> &'static [crate::audio_haptics::mapping::Preset] {
        let mode = self.app.audio_hap.algorithm_mode.load(Relaxed);
        crate::audio_haptics::mapping::presets_for_mode(mode)
    }

    /// 当前内置档是否已调过参数；旧别名只参与查表，不改配置名称。
    /// 同名用户条目优先，不把用户预设误判为内置调校。
    pub fn audio_builtin_preset_adjusted(a: &crate::config::AudioHapticsConfig) -> bool {
        if a.presets.iter().any(|p| p.name == a.preset) { return false; }
        let Some(p) = crate::audio_haptics::mapping::preset_by_name(&a.preset) else { return false; };
        let expected = builtin_audio_entry(p);
        let mut actual = crate::config::AudioPresetConfig::from_audio(a, p.name);
        actual.user_modified = false;
        actual != expected
    }

    /// 按名查内置预设。
    pub fn audio_preset_by_name(
        &self,
        name: &str,
    ) -> Option<&'static crate::audio_haptics::mapping::Preset> {
        crate::audio_haptics::mapping::preset_by_name(name)
    }

    /// 内置预设保护名 (与内置重名的自定义/导入一律拒绝, 旧 is_protected_preset 语义)。
    pub fn audio_preset_protected(&self, name: &str) -> bool {
        crate::audio_haptics::mapping::is_protected_preset(name)
    }

    /// 引擎遥测快照 (旧 audio_page 帧首 try_lock + clone 的等价物;
    /// Mutex 被引擎占用时返回 None, GUI 显示"本帧跳过")。
    pub fn audio_telemetry(&self) -> Option<crate::state::audio_state::AudioTelemetry> {
        self.app.audio_hap.telemetry.try_lock().ok().map(|t| t.clone())
    }

    /// 音频页只需一个校准结果，无需构造含全部游戏、手柄和更新状态的快照。
    pub fn audio_calibration_result(&self) -> u32 {
        self.app.audio_hap.calib_result.load(Relaxed)
    }

    /// 引擎状态码 (AUDIO_STATUS_* 常量口径; 状态名走 snapshot.audio.status)。
    pub fn audio_status_code(&self) -> u8 {
        self.app.audio_hap.status_code()
    }

    /// ★v24.61 应用预设 (按名; **同名自定义优先**, 否则内置 —— 对齐震动区
    /// pick_preset_for_apply 语义)。返回 false = 找不到该预设。
    pub fn apply_audio_preset_by_name(&self, name: &str) -> anyhow::Result<bool> {
        let custom = self.cfg.with_config(|c| {
            c.audio_haptics
                .presets
                .iter()
                .find(|p| p.name == name)
                .cloned()
        });
        let entry = match custom {
            Some(e) => e,
            None => match self.audio_preset_by_name(name) {
                Some(p) => builtin_audio_entry(p),
                None => return Ok(false),
            },
        };
        self.apply_audio_preset_entry(&entry)?;
        Ok(true)
    }

    /// 把预设条目写进 config 引擎字段 (不改 enabled / 白名单; 写 preset 名),
    /// `apply_config` 镜像即时生效 + 立即落盘 (旧 apply_preset_entry 语义)。
    pub fn apply_audio_preset_entry(
        &self,
        e: &crate::config::AudioPresetConfig,
    ) -> anyhow::Result<()> {
        self.update_audio_config(|a| e.apply_to(a));
        self.cfg.save_all_now()?;
        Ok(())
    }
}

#[cfg(test)]
mod memory_tests {
    use super::*;
    use crate::config::{AppConfig, AudioModeSnapshot};
    use std::sync::{Arc, RwLock};

    // 不起保存线程，测试退出即可完整释放临时目录。
    fn backend(tag: &str) -> (BackendService, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("audio_backend_{tag}_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Config.toml");
        let config = AppConfig::default();
        let app = Arc::new(crate::state::AppState::new(config.clone()).unwrap());
        let b = BackendService {
            cfg: Arc::new(super::super::config_store::ConfigStore::new(config, &path)),
            app,
            update: crate::update::UpdateManager::new(),
            events: RwLock::new(Default::default()),
            started_at: std::time::Instant::now(),
            tray_ready: std::sync::atomic::AtomicBool::new(false),
        };
        (b, path)
    }

    #[test]
    fn test_switch_and_last_slider_value_survive_flush_and_reload() {
        let (b, path) = backend("bcd_flush");
        b.set_audio_algorithm_mode(1);
        b.update_audio_config(|a| a.separation_test.set(1, true));
        for v in 1..=100 {
            b.update_audio_config(|a| a.master_gain_pct = v);
        }
        assert!(b.app.audio_hap.separation_test.load(Relaxed));
        assert_eq!(b.app.audio_hap.master_gain.load(Relaxed), 100);
        assert!(b.cfg.any_dirty());
        b.flush_all();
        assert!(!b.cfg.any_dirty());
        let saved = AppConfig::load_from_file(&path).unwrap().audio_haptics;
        assert_eq!(saved.mode_snapshots.b.unwrap().master_gain_pct, 100);
        assert!(saved.separation_test.enabled(1));
        assert!(!saved.separation_test.enabled(2) && !saved.separation_test.enabled(3));
        b.set_audio_algorithm_mode(0);
        assert!(!b.app.audio_hap.separation_test.load(Relaxed));
        b.set_audio_algorithm_mode(1);
        assert!(b.app.audio_hap.separation_test.load(Relaxed));
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn backend_mode_first_visit_noop_and_exact_restore() {
        let (b, path) = backend("switch");
        let token = b.app.audio_hap.audio_config_token();
        b.set_audio_algorithm_mode(0);
        assert_eq!(b.app.audio_hap.audio_config_token(), token);
        assert!(!b.cfg.any_dirty());
        assert!(!path.exists());
        b.update_audio_config(|a| { a.master_gain_pct = 109; a.c_upgrade_pct = 27; });
        let original = b.with_config(|c| AudioModeSnapshot::capture(&c.audio_haptics));
        for mode in 1..=3 {
            b.set_audio_algorithm_mode(mode);
            b.with_config(|c| {
                let p = &crate::audio_haptics::mapping::presets_for_mode(mode)[0];
                assert_eq!(c.audio_haptics.preset, p.name);
                assert_eq!(c.audio_haptics.master_gain_pct, p.master_gain_pct);
                assert_eq!(c.audio_haptics.smart_strength_pct, 70);
            });
        }
        b.update_audio_config(|a| { a.master_gain_pct = 93; a.smart_duration_pct = 24; });
        b.save_audio_preset("我的 D").unwrap();
        b.set_audio_algorithm_mode(0);
        assert_eq!(b.with_config(|c| AudioModeSnapshot::capture(&c.audio_haptics)), original);
        b.set_audio_algorithm_mode(3);
        b.apply_audio_preset_by_name("我的 D").unwrap();
        let loaded = AppConfig::load_from_file(&path).unwrap();
        assert_eq!(loaded.audio_haptics.master_gain_pct, 93);
        assert_eq!(loaded.audio_haptics.smart_duration_pct, 24);
        assert_eq!(loaded.audio_haptics.d_profile_id.as_deref(), Some("balanced"));
        assert_eq!(loaded.audio_haptics.d_profile_revision, 1);
        assert_eq!(loaded.audio_haptics.mode_snapshots.d.as_ref().unwrap().preset, "我的 D");
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn first_visit_uses_same_name_custom_then_restores_its_snapshot() {
        let (b, path) = backend("custom_first");
        // 覆盖五个目标模式；先到 B，保证 A 也是未访问槽。
        for mode in 0..=4 {
            let mut a = crate::config::AudioHapticsConfig::default();
            a.audio_algorithm_mode = Some(if mode == 0 { "b" } else { "a" }.into());
            let builtin = &crate::audio_haptics::mapping::presets_for_mode(mode)[0];
            let mut custom = builtin_audio_entry(builtin);
            assert_eq!(custom.schema_version, 1);
            custom.user_modified = true;
            custom.master_gain_pct = 113;
            custom.smart_strength_pct = 25;
            custom.c_bgm_filter = false;
            a.presets.push(custom.clone());
            b.update_audio_config(|target| *target = a);
            b.set_audio_algorithm_mode(mode);
            let expected = b.with_config(|c| {
                let current = &c.audio_haptics;
                assert_eq!(current.preset, custom.name);
                assert_eq!(current.master_gain_pct, 113);
                assert_eq!(current.smart_strength_pct, 25);
                assert!(!current.c_bgm_filter);
                assert_eq!(current.presets[0], custom);
                assert_eq!(current.mode_snapshots.get(mode).unwrap(), &AudioModeSnapshot::capture(current));
                AudioModeSnapshot::capture(current)
            });
            let disk = AppConfig::load_from_file(&path).unwrap();
            assert_eq!(AudioModeSnapshot::capture(&disk.audio_haptics), expected);
            b.set_audio_algorithm_mode(if mode == 0 { 1 } else { 0 });
            b.set_audio_algorithm_mode(mode);
            assert_eq!(b.with_config(|c| AudioModeSnapshot::capture(&c.audio_haptics)), expected);
        }
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn calibration_updates_current_slot_and_direct_modes_reject_it() {
        let (b, path) = backend("calibration");
        b.app.audio_hap.calib_result.store(377, Relaxed);
        assert_eq!(b.audio_apply_calib().unwrap(), 377);
        b.with_config(|c| assert_eq!(c.audio_haptics.mode_snapshots.a.as_ref().unwrap().mask_threshold, 377));
        for mode in [3, 4] {
            b.set_audio_algorithm_mode(mode);
            let before = b.with_config(|c| AudioModeSnapshot::capture(&c.audio_haptics));
            b.app.audio_hap.calib_result.store(999, Relaxed);
            assert_eq!(b.audio_apply_calib().unwrap(), 0);
            assert_eq!(b.with_config(|c| AudioModeSnapshot::capture(&c.audio_haptics)), before);
        }
        b.set_audio_algorithm_mode(0);
        assert_eq!(b.with_config(|c| c.audio_haptics.mask_threshold), 377);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn cinema_presets_apply_to_runtime_and_reload_with_independent_levels() {
        use crate::state::audio_state::AUDIO_ALGO_E;
        let (b, path) = backend("cinema");
        b.set_audio_algorithm_mode(AUDIO_ALGO_E);
        let table = b.audio_builtin_presets();
        assert_eq!(table.len(), 3);
        b.with_config(|c| assert_eq!(c.audio_haptics.preset, "影院标准"));
        for (p, (name, gain, threshold)) in table.iter().zip([
            ("影院标准", 100, 200), ("夜间轻柔", 55, 320), ("动作增强", 130, 150),
        ]) {
            assert_eq!(p.name, name);
            assert!(b.audio_preset_protected(name));
            assert!(b.apply_audio_preset_by_name(name).unwrap());
            let state = &b.app.audio_hap;
            assert_eq!(state.master_gain.load(Relaxed), gain);
            assert_eq!(state.mask_threshold.load(Relaxed), threshold);
            assert_eq!(state.low_gain.load(Relaxed), 100);
            assert_eq!(state.high_gain.load(Relaxed), 100);
            b.with_config(|c| assert!(!BackendService::audio_builtin_preset_adjusted(&c.audio_haptics)));
        }
        b.update_audio_config(|a| { a.low_gain_pct = 73; a.high_gain_pct = 89; });
        b.set_audio_algorithm_mode(1);
        b.set_audio_algorithm_mode(AUDIO_ALGO_E);
        let saved = AppConfig::load_from_file(&path).unwrap().audio_haptics;
        assert_eq!(saved.resolved_mode(), AUDIO_ALGO_E);
        assert_eq!(saved.preset, "动作增强");
        assert_eq!((saved.low_gain_pct, saved.high_gain_pct), (73, 89));
        assert!(BackendService::audio_builtin_preset_adjusted(&saved));
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
