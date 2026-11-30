use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::domain::schedule_models::{AutoSwitchConfig, AutoSwitchMode};
use crate::domain::settings_models::{AppFullSnapshot, AppSettings, SupportedLanguage};
use crate::domain::theme_models::{
    AppearanceSnapshot, BuiltinThemeCategory, CustomThemeRecord, CustomThemeUpsertInput,
    LiveSystemAppearance, ThemeMode, WallpaperFitStyle, WindowsBuiltinTheme,
};
use crate::domain::{epoch_ms_now, WinThemeError};
use crate::services::auto_switch_service::auto_switch_scheduler::{
    evaluate_transition_decision, mode_from_light_flag, TransitionDecision,
};
use crate::services::auto_switch_service::context_guard::{
    is_fullscreen_or_game_active, is_on_battery_power,
};
use crate::services::auto_switch_service::solar_calculator::{
    compute_solar_schedule, current_local_clock,
};
use crate::services::custom_theme_service::{default_wintheme_data_dir, CustomThemeStore};
use crate::services::system_theme_service::{expand_windows_env_vars, scan_windows_themes};
use crate::services::win32_appearance_service::{
    apply_live_wallpaper_on_desktop, apply_wallpaper_and_broadcast, broadcast_theme_change,
    classify_wallpaper_media, is_live_desktop_media, launch_native_theme_file,
    load_wallpaper_preview_data_url, read_current_wallpaper_path, read_cursor_schemes,
    read_live_appearance_from_registry, read_sound_schemes, read_windows_startup_enabled,
    stop_live_wallpaper_on_desktop, sync_windows_startup_registry, write_personalize_and_accent,
    LocalMediaServer, PersonalizeWriteSpec,
};

const MAX_WALLPAPER_CACHE_ENTRIES: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ManualPhaseOverride {
    phase: ThemeMode,
    expires_at_epoch_ms: i64,
}

struct InnerState {
    store: CustomThemeStore,
    cached_system_themes: Vec<WindowsBuiltinTheme>,
    wallpaper_preview_cache: HashMap<String, Option<String>>,
    media_server: Arc<LocalMediaServer>,
    active_live_wallpaper: String,
    last_auto_event_message: String,
    manual_override: Option<ManualPhaseOverride>,
}

/// Thread-safe application service container shared across IPC commands, System Tray, and Tokio Scheduler.
#[derive(Clone)]
pub struct AppContainer {
    inner: Arc<Mutex<InnerState>>,
    explicit_quit: Arc<AtomicBool>,
}

impl AppContainer {
    /// Initializes the application container using `%LOCALAPPDATA%\WinTheme`.
    pub fn new() -> Result<Self, WinThemeError> {
        Self::with_data_dir(default_wintheme_data_dir())
    }

    /// Initializes the application container at an explicit directory (also used by unit tests).
    pub fn with_data_dir(root_dir: PathBuf) -> Result<Self, WinThemeError> {
        let store = CustomThemeStore::open(root_dir)?;
        let mut settings = store.load_settings()?;
        let live_startup = read_windows_startup_enabled();
        if settings.start_with_windows != live_startup {
            settings.start_with_windows = live_startup;
            let _ = store.save_settings(settings);
        }

        let live = read_live_now();
        let system_themes = scan_windows_themes(&live.current_theme_path);
        let media_server = LocalMediaServer::start()?;

        Ok(Self {
            inner: Arc::new(Mutex::new(InnerState {
                store,
                cached_system_themes: system_themes,
                wallpaper_preview_cache: HashMap::new(),
                media_server,
                active_live_wallpaper: String::new(),
                last_auto_event_message: String::new(),
                manual_override: None,
            })),
            explicit_quit: Arc::new(AtomicBool::new(false)),
        })
    }

    pub fn shutdown_all(&self) {
        self.stop_active_live_layer();
    }

    pub fn should_close_to_tray(&self) -> bool {
        if self.explicit_quit.load(Ordering::SeqCst) {
            return false;
        }
        let Ok(guard) = self.inner.lock() else {
            return false;
        };
        guard
            .store
            .load_settings()
            .map(|s| s.close_to_tray)
            .unwrap_or(true)
    }

    pub fn mark_explicit_quit(&self) {
        self.explicit_quit.store(true, Ordering::SeqCst);
    }

    pub fn current_language(&self) -> SupportedLanguage {
        let Ok(guard) = self.inner.lock() else {
            return SupportedLanguage::Vi;
        };
        guard
            .store
            .load_settings()
            .map(|s| s.language)
            .unwrap_or(SupportedLanguage::Vi)
    }

    pub fn current_update_settings(&self) -> (bool, String) {
        let fallback = (
            true,
            crate::domain::settings_models::DEFAULT_GITHUB_RELEASE_URL.to_string(),
        );
        let Ok(guard) = self.inner.lock() else {
            return fallback;
        };
        guard
            .store
            .load_settings()
            .map(|s| (s.auto_check_updates, s.update_feed_url))
            .unwrap_or(fallback)
    }

    pub fn get_wallpaper_preview(&self, raw_path: &str) -> Result<Option<String>, WinThemeError> {
        let key = raw_path.trim().to_ascii_lowercase();
        if key.is_empty() {
            return Ok(None);
        }

        let (cached, media_server) = {
            let guard = self
                .inner
                .lock()
                .map_err(|_| WinThemeError::Win32("state lock poisoned".to_string()))?;
            (
                guard.wallpaper_preview_cache.get(&key).cloned(),
                Arc::clone(&guard.media_server),
            )
        };
        if let Some(hit) = cached {
            return Ok(hit);
        }

        let expanded = expand_windows_env_vars(raw_path.trim());
        let loaded = match media_server.register_media_file(&expanded)? {
            Some(stream_url) => Some(stream_url),
            None => load_wallpaper_preview_data_url(&expanded)?,
        };

        if let Ok(mut guard) = self.inner.lock() {
            if guard.wallpaper_preview_cache.len() >= MAX_WALLPAPER_CACHE_ENTRIES {
                guard.wallpaper_preview_cache.clear();
            }
            guard.wallpaper_preview_cache.insert(key, loaded.clone());
        }
        Ok(loaded)
    }

    pub fn build_full_snapshot(&self, rescan: bool) -> Result<AppFullSnapshot, WinThemeError> {
        let mut live = read_live_now();
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| WinThemeError::Win32("state lock poisoned".to_string()))?;

        if !guard.active_live_wallpaper.is_empty() {
            live.current_wallpaper = guard.active_live_wallpaper.clone();
        }

        if rescan || guard.cached_system_themes.is_empty() {
            guard.cached_system_themes = scan_windows_themes(&live.current_theme_path);
        } else {
            sync_active_flag(&mut guard.cached_system_themes, &live.current_theme_path);
        }

        let custom_themes = guard.store.list_custom_themes()?;
        let last_snapshot = guard.store.load_last_snapshot()?;
        let schedule_config = guard.store.load_schedule()?;
        let app_settings = guard.store.load_settings()?;
        let solar_computation = compute_solar_schedule(&schedule_config, current_local_clock());

        Ok(AppFullSnapshot {
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            is_windows: cfg!(windows),
            system_themes: guard.cached_system_themes.clone(),
            custom_themes,
            current_appearance: live,
            last_snapshot,
            schedule_config,
            solar_computation,
            app_settings,
            cursor_schemes: read_cursor_schemes(),
            sound_schemes: read_sound_schemes(),
            last_auto_event_message: guard.last_auto_event_message.clone(),
        })
    }

    pub fn apply_builtin_theme(
        &self,
        theme_id: &str,
        method: &str,
    ) -> Result<AppFullSnapshot, WinThemeError> {
        self.apply_builtin_theme_internal(theme_id, method, true)
    }

    fn apply_builtin_theme_internal(
        &self,
        theme_id: &str,
        method: &str,
        is_manual: bool,
    ) -> Result<AppFullSnapshot, WinThemeError> {
        let theme = {
            let guard = self
                .inner
                .lock()
                .map_err(|_| WinThemeError::Win32("state lock poisoned".to_string()))?;
            guard
                .cached_system_themes
                .iter()
                .find(|t| t.id == theme_id)
                .cloned()
                .ok_or_else(|| WinThemeError::NotFound(format!("system theme {theme_id}")))?
        };

        let previous = self.capture_snapshot_internal("before_apply_builtin_theme")?;
        self.stop_active_live_layer();

        let spec = PersonalizeWriteSpec {
            system_mode: theme.system_mode,
            app_mode: theme.app_mode,
            accent_color_hex: theme.accent_color_hex.clone(),
            enable_transparency: theme.enable_transparency,
            color_prevalence: theme.color_prevalence,
            current_theme_path: Some(theme.file_path.clone()),
        };
        self.apply_desktop_theme_spec(
            &spec,
            &theme.wallpaper_path,
            theme.wallpaper_style,
            &previous,
        )?;

        if method == "native" || matches!(theme.category, BuiltinThemeCategory::EaseOfAccess) {
            let _ = launch_native_theme_file(&theme.file_path);
        }

        if is_manual {
            self.record_manual_phase_override();
        }
        self.build_full_snapshot(true)
    }

    pub fn switch_quick_mode(&self, mode: ThemeMode) -> Result<AppFullSnapshot, WinThemeError> {
        self.switch_quick_mode_internal(mode, true)
    }

    fn switch_quick_mode_internal(
        &self,
        mode: ThemeMode,
        is_manual: bool,
    ) -> Result<AppFullSnapshot, WinThemeError> {
        let previous = self.capture_snapshot_internal("before_quick_mode_switch")?;
        let (spec, wallpaper_path, fit_style) = self.resolve_quick_mode_target(mode, &previous)?;
        self.apply_desktop_theme_spec(&spec, &wallpaper_path, fit_style, &previous)?;
        if is_manual {
            self.record_manual_phase_override();
        }
        self.build_full_snapshot(true)
    }

    pub fn upsert_custom_theme(
        &self,
        input: CustomThemeUpsertInput,
    ) -> Result<AppFullSnapshot, WinThemeError> {
        {
            let guard = self
                .inner
                .lock()
                .map_err(|_| WinThemeError::Win32("state lock poisoned".to_string()))?;
            let _ = guard.store.upsert_custom_theme(input)?;
        }
        self.build_full_snapshot(false)
    }

    pub fn delete_custom_themes(&self, ids: &[String]) -> Result<AppFullSnapshot, WinThemeError> {
        {
            let guard = self
                .inner
                .lock()
                .map_err(|_| WinThemeError::Win32("state lock poisoned".to_string()))?;
            let _ = guard.store.delete_custom_themes(ids)?;
        }
        self.build_full_snapshot(false)
    }

    pub fn apply_custom_theme(
        &self,
        id: &str,
        phase_override: Option<ThemeMode>,
    ) -> Result<AppFullSnapshot, WinThemeError> {
        let record = {
            let guard = self
                .inner
                .lock()
                .map_err(|_| WinThemeError::Win32("state lock poisoned".to_string()))?;
            guard
                .store
                .get_custom_theme(id)?
                .ok_or_else(|| WinThemeError::NotFound(format!("custom theme {id}")))?
        };

        let previous = self.capture_snapshot_internal("before_apply_custom_theme")?;
        let effective_sys = phase_override.unwrap_or(record.system_mode);
        let effective_app = phase_override.unwrap_or(record.app_mode);
        let wallpaper = select_custom_wallpaper(&record, effective_sys);

        let spec = PersonalizeWriteSpec {
            system_mode: effective_sys,
            app_mode: effective_app,
            accent_color_hex: record.accent_color_hex.clone(),
            enable_transparency: record.enable_transparency,
            color_prevalence: record.color_prevalence,
            current_theme_path: None,
        };
        self.apply_desktop_theme_spec(&spec, wallpaper, record.wallpaper_style, &previous)?;
        if phase_override.is_none() {
            self.record_manual_phase_override();
        }
        self.build_full_snapshot(false)
    }

    pub fn export_custom_theme_file(
        &self,
        id: &str,
        target_dir: Option<&str>,
    ) -> Result<CustomThemeRecord, WinThemeError> {
        let guard = self
            .inner
            .lock()
            .map_err(|_| WinThemeError::Win32("state lock poisoned".to_string()))?;
        let dir_path = target_dir
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        guard.store.export_custom_theme(id, dir_path.as_deref())
    }

    pub fn import_theme_file(&self, file_path: &str) -> Result<AppFullSnapshot, WinThemeError> {
        {
            let guard = self
                .inner
                .lock()
                .map_err(|_| WinThemeError::Win32("state lock poisoned".to_string()))?;
            let _ = guard.store.import_windows_theme_file(Path::new(file_path))?;
        }
        self.build_full_snapshot(false)
    }

    pub fn update_auto_switch_config(
        &self,
        config: AutoSwitchConfig,
    ) -> Result<AppFullSnapshot, WinThemeError> {
        {
            let guard = self
                .inner
                .lock()
                .map_err(|_| WinThemeError::Win32("state lock poisoned".to_string()))?;
            let _ = guard.store.save_schedule(config)?;
        }
        let _ = self.evaluate_auto_switch_tick(true)?;
        self.build_full_snapshot(false)
    }

    pub fn toggle_auto_switch_from_tray(&self) -> Result<AppFullSnapshot, WinThemeError> {
        let mut config = {
            let guard = self
                .inner
                .lock()
                .map_err(|_| WinThemeError::Win32("state lock poisoned".to_string()))?;
            guard.store.load_schedule()?
        };
        config.enabled = !config.enabled;
        if config.enabled && matches!(config.mode, AutoSwitchMode::Off) {
            config.mode = AutoSwitchMode::SunsetSunrise;
        }
        config.paused_until_epoch_ms = 0;
        self.update_auto_switch_config(config)
    }

    pub fn pause_auto_switch(&self, hours: i64) -> Result<AppFullSnapshot, WinThemeError> {
        let mut config = {
            let guard = self
                .inner
                .lock()
                .map_err(|_| WinThemeError::Win32("state lock poisoned".to_string()))?;
            guard.store.load_schedule()?
        };
        config.paused_until_epoch_ms = if hours <= 0 {
            0
        } else {
            epoch_ms_now() + hours.saturating_mul(3_600_000)
        };
        {
            let guard = self
                .inner
                .lock()
                .map_err(|_| WinThemeError::Win32("state lock poisoned".to_string()))?;
            let _ = guard.store.save_schedule(config)?;
        }
        self.build_full_snapshot(false)
    }

    /// Evaluates auto-switch policy and returns `(did_change_appearance, snapshot)`.
    pub fn evaluate_auto_switch_tick(&self, force: bool) -> Result<(bool, AppFullSnapshot), WinThemeError> {
        let mut live = read_live_now();
        let (config, manual_override) = {
            let mut guard = self
                .inner
                .lock()
                .map_err(|_| WinThemeError::Win32("state lock poisoned".to_string()))?;
            if force {
                guard.manual_override = None;
            }
            if !guard.active_live_wallpaper.is_empty() {
                live.current_wallpaper = guard.active_live_wallpaper.clone();
            }
            let cfg = guard.store.load_schedule()?;
            if !guard.active_live_wallpaper.is_empty() {
                let should_pause = cfg.pause_on_fullscreen && live.is_fullscreen_busy;
                guard.media_server.set_paused(should_pause);
            }
            (cfg, guard.manual_override)
        };
        let now_ms = epoch_ms_now();
        let solar = compute_solar_schedule(&config, current_local_clock());
        let battery_forces_dark = config.dark_on_battery_saver && live.on_battery;
        if !force {
            if let Some(ov) = manual_override {
                if is_manual_override_active(ov, now_ms, solar.target_phase, battery_forces_dark) {
                    let snap = self.build_full_snapshot(false)?;
                    return Ok((false, snap));
                }
                self.clear_manual_phase_override();
            }
        }
        let desired_phase = if battery_forces_dark {
            ThemeMode::Dark
        } else {
            solar.target_phase
        };
        let schedule_active = config.enabled && !matches!(config.mode, AutoSwitchMode::Off);
        let not_paused = config.paused_until_epoch_ms <= now_ms;
        let deferred_by_fullscreen =
            !force && schedule_active && config.pause_on_fullscreen && live.is_fullscreen_busy;
        let polarity_in_sync = self.is_phase_polarity_in_sync(&config, desired_phase, &live);
        let wallpaper_out_of_sync =
            schedule_active && not_paused && !self.is_phase_wallpaper_in_sync(&config, desired_phase, &live);

        if !force
            && schedule_active
            && not_paused
            && !deferred_by_fullscreen
            && polarity_in_sync
            && !wallpaper_out_of_sync
        {
            let snap = self.build_full_snapshot(false)?;
            return Ok((false, snap));
        }

        let needs_sync = !deferred_by_fullscreen && (wallpaper_out_of_sync || !polarity_in_sync);
        let decision = evaluate_transition_decision(
            &config,
            &solar,
            &live,
            now_ms,
            force || needs_sync,
        );

        let target_mode = match decision {
            TransitionDecision::SwitchTo(mode) => mode,
            TransitionDecision::NoChange | TransitionDecision::DeferredFullscreen => {
                if matches!(decision, TransitionDecision::DeferredFullscreen) {
                    self.set_last_auto_event("Deferred transition: fullscreen game/app active");
                }
                let snap = self.build_full_snapshot(false)?;
                return Ok((false, snap));
            }
        };

        let target_theme_ref = match target_mode {
            ThemeMode::Light => config.preferred_light_theme_id.as_str(),
            ThemeMode::Dark => config.preferred_dark_theme_id.as_str(),
        };

        self.apply_preferred_target(target_theme_ref, target_mode)?;
        let mode_label = if matches!(target_mode, ThemeMode::Light) {
            "Light"
        } else {
            "Dark"
        };
        self.set_last_auto_event(&format!("Auto-switched Windows to {mode_label} appearance"));
        let snap = self.build_full_snapshot(false)?;
        Ok((true, snap))
    }

    pub fn update_app_settings(&self, settings: AppSettings) -> Result<AppFullSnapshot, WinThemeError> {
        sync_windows_startup_registry(settings.start_with_windows, settings.start_minimized_to_tray)?;
        {
            let guard = self
                .inner
                .lock()
                .map_err(|_| WinThemeError::Win32("state lock poisoned".to_string()))?;
            let _ = guard.store.save_settings(settings)?;
        }
        self.build_full_snapshot(false)
    }

    pub fn capture_snapshot_now(&self, reason: &str) -> Result<AppFullSnapshot, WinThemeError> {
        let _ = self.capture_snapshot_internal(reason)?;
        self.build_full_snapshot(false)
    }

    pub fn rollback_last_snapshot(&self) -> Result<AppFullSnapshot, WinThemeError> {
        let snapshot = {
            let guard = self
                .inner
                .lock()
                .map_err(|_| WinThemeError::Win32("state lock poisoned".to_string()))?;
            guard
                .store
                .load_last_snapshot()?
                .ok_or_else(|| WinThemeError::NotFound("no saved snapshot to rollback".to_string()))?
        };
        let current = self.capture_snapshot_internal("before_rollback")?;
        let spec = PersonalizeWriteSpec {
            system_mode: if snapshot.appearance.system_uses_light {
                ThemeMode::Light
            } else {
                ThemeMode::Dark
            },
            app_mode: if snapshot.appearance.apps_use_light {
                ThemeMode::Light
            } else {
                ThemeMode::Dark
            },
            accent_color_hex: snapshot.appearance.accent_color_hex.clone(),
            enable_transparency: snapshot.appearance.enable_transparency,
            color_prevalence: snapshot.appearance.color_prevalence,
            current_theme_path: if snapshot.appearance.current_theme_path.is_empty() {
                None
            } else {
                Some(snapshot.appearance.current_theme_path.clone())
            },
        };
        self.apply_desktop_theme_spec(
            &spec,
            &snapshot.appearance.current_wallpaper,
            WallpaperFitStyle::Fill,
            &current,
        )?;
        self.set_last_auto_event(&format!("Rolled back appearance to snapshot {}", snapshot.snapshot_id));
        self.record_manual_phase_override();
        self.build_full_snapshot(true)
    }

    fn apply_preferred_target(
        &self,
        theme_ref: &str,
        phase: ThemeMode,
    ) -> Result<(), WinThemeError> {
        let trimmed = theme_ref.trim();
        if let Some(sys_id) = trimmed.strip_prefix("system:") {
            let _ = self.apply_builtin_theme_internal(sys_id, "fast", false)?;
            return Ok(());
        }
        if let Some(custom_id) = trimmed.strip_prefix("custom:") {
            let _ = self.apply_custom_theme(custom_id, Some(phase))?;
            return Ok(());
        }
        let _ = self.switch_quick_mode_internal(phase, false)?;
        Ok(())
    }

    fn record_manual_phase_override(&self) {
        let Ok(mut guard) = self.inner.lock() else {
            return;
        };
        let Ok(config) = guard.store.load_schedule() else {
            return;
        };
        let solar = compute_solar_schedule(&config, current_local_clock());
        let duration_ms = i64::from(solar.next_transition_in_minutes.max(1)).saturating_mul(60_000);
        guard.manual_override = Some(ManualPhaseOverride {
            phase: solar.target_phase,
            expires_at_epoch_ms: epoch_ms_now().saturating_add(duration_ms),
        });
    }

    fn clear_manual_phase_override(&self) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.manual_override = None;
        }
    }

    fn is_phase_polarity_in_sync(
        &self,
        config: &AutoSwitchConfig,
        desired: ThemeMode,
        live: &LiveSystemAppearance,
    ) -> bool {
        let target_ref = match desired {
            ThemeMode::Light => config.preferred_light_theme_id.trim(),
            ThemeMode::Dark => config.preferred_dark_theme_id.trim(),
        };
        let (expected_sys, expected_app) = if let Some(sys_id) = target_ref.strip_prefix("system:") {
            self.inner
                .lock()
                .ok()
                .and_then(|guard| {
                    guard
                        .cached_system_themes
                        .iter()
                        .find(|t| t.id == sys_id)
                        .map(|t| (t.system_mode, t.app_mode))
                })
                .unwrap_or((desired, desired))
        } else {
            (desired, desired)
        };
        let live_sys = mode_from_light_flag(live.system_uses_light);
        let live_app = mode_from_light_flag(live.apps_use_light);
        live_sys == expected_sys && live_app == expected_app
    }

    fn resolve_quick_mode_target(
        &self,
        mode: ThemeMode,
        previous: &AppearanceSnapshot,
    ) -> Result<(PersonalizeWriteSpec, String, WallpaperFitStyle), WinThemeError> {
        let (custom_themes, system_themes) = {
            let guard = self
                .inner
                .lock()
                .map_err(|_| WinThemeError::Win32("state lock poisoned".to_string()))?;
            (
                guard.store.list_custom_themes()?,
                guard.cached_system_themes.clone(),
            )
        };

        if let Some(custom_target) =
            find_matching_custom_pair(&custom_themes, &previous.appearance.current_wallpaper, mode)
        {
            return Ok(custom_target);
        }

        if let Some(builtin_target) = find_matching_builtin_for_mode(
            &system_themes,
            &previous.appearance.current_theme_path,
            mode,
        ) {
            return Ok(builtin_target);
        }

        let fallback_raw = match mode {
            ThemeMode::Light => "%SystemRoot%\\Web\\Wallpaper\\Windows\\img0.jpg",
            ThemeMode::Dark => "%SystemRoot%\\Web\\Wallpaper\\Windows\\img19.jpg",
        };
        let fallback_expanded = expand_windows_env_vars(fallback_raw);
        let fallback_wallpaper = if Path::new(&fallback_expanded).is_file() {
            fallback_expanded
        } else {
            String::new()
        };
        let spec = PersonalizeWriteSpec {
            system_mode: mode,
            app_mode: mode,
            accent_color_hex: previous.appearance.accent_color_hex.clone(),
            enable_transparency: previous.appearance.enable_transparency,
            color_prevalence: previous.appearance.color_prevalence,
            current_theme_path: None,
        };
        Ok((spec, fallback_wallpaper, WallpaperFitStyle::Fill))
    }

    fn is_phase_wallpaper_in_sync(
        &self,
        config: &AutoSwitchConfig,
        desired: ThemeMode,
        live: &LiveSystemAppearance,
    ) -> bool {
        let target_ref = match desired {
            ThemeMode::Light => config.preferred_light_theme_id.trim(),
            ThemeMode::Dark => config.preferred_dark_theme_id.trim(),
        };
        let expected_raw = self.expected_wallpaper_for_target(target_ref, desired, live);
        let expected = expand_windows_env_vars(expected_raw.trim());
        if expected.is_empty() || !Path::new(&expected).exists() {
            return true;
        }
        live.current_wallpaper.trim().eq_ignore_ascii_case(&expected)
    }

    fn expected_wallpaper_for_target(
        &self,
        target_ref: &str,
        desired: ThemeMode,
        live: &LiveSystemAppearance,
    ) -> String {
        if let Some(sys_id) = target_ref.strip_prefix("system:") {
            let Ok(guard) = self.inner.lock() else {
                return String::new();
            };
            return guard
                .cached_system_themes
                .iter()
                .find(|t| t.id == sys_id && !t.is_slideshow)
                .map(|t| t.wallpaper_path.clone())
                .unwrap_or_default();
        }
        if let Some(custom_id) = target_ref.strip_prefix("custom:") {
            let Ok(guard) = self.inner.lock() else {
                return String::new();
            };
            return guard
                .store
                .get_custom_theme(custom_id)
                .ok()
                .flatten()
                .map(|r| select_custom_wallpaper(&r, desired).to_string())
                .unwrap_or_default();
        }
        let temp_snap = AppearanceSnapshot {
            snapshot_id: String::new(),
            created_at: String::new(),
            reason: "sync_check".to_string(),
            appearance: live.clone(),
        };
        self.resolve_quick_mode_target(desired, &temp_snap)
            .map(|(_, wp, _)| wp)
            .unwrap_or_default()
    }

    fn capture_snapshot_internal(&self, reason: &str) -> Result<AppearanceSnapshot, WinThemeError> {
        let mut live = read_live_now();
        let guard = self
            .inner
            .lock()
            .map_err(|_| WinThemeError::Win32("state lock poisoned".to_string()))?;
        if !guard.active_live_wallpaper.is_empty() {
            live.current_wallpaper = guard.active_live_wallpaper.clone();
        }
        guard.store.save_snapshot(reason, live)
    }

    fn stop_active_live_layer(&self) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.active_live_wallpaper.clear();
            guard.media_server.set_inactive();
        }
        stop_live_wallpaper_on_desktop();
    }

    fn apply_desktop_theme_spec(
        &self,
        spec: &PersonalizeWriteSpec,
        wallpaper_path: &str,
        fit_style: WallpaperFitStyle,
        previous: &AppearanceSnapshot,
    ) -> Result<(), WinThemeError> {
        let trimmed = wallpaper_path.trim();
        let expanded = expand_windows_env_vars(trimmed);
        if !expanded.is_empty() && is_live_desktop_media(Path::new(&expanded)) {
            if let Err(err) = write_personalize_and_accent(spec) {
                let _ = apply_snapshot_raw(previous);
                return Err(err);
            }
            let _ = apply_wallpaper_and_broadcast("", fit_style);
            self.activate_live_wallpaper(&expanded, fit_style)?;
            self.sync_app_theme_mode_setting(spec.app_mode);
            return Ok(());
        }

        if !expanded.is_empty() {
            self.stop_active_live_layer();
        }
        apply_spec_with_rollback(spec, &expanded, fit_style, previous)?;
        self.sync_app_theme_mode_setting(spec.app_mode);
        Ok(())
    }

    fn sync_app_theme_mode_setting(&self, mode: ThemeMode) {
        let Ok(guard) = self.inner.lock() else {
            return;
        };
        let Ok(mut settings) = guard.store.load_settings() else {
            return;
        };
        if settings.app_theme_mode != mode {
            settings.app_theme_mode = mode;
            let _ = guard.store.save_settings(settings);
        }
    }

    fn activate_live_wallpaper(
        &self,
        media_path: &str,
        fit_style: WallpaperFitStyle,
    ) -> Result<(), WinThemeError> {
        let media_server = {
            let guard = self
                .inner
                .lock()
                .map_err(|_| WinThemeError::Win32("state lock poisoned".to_string()))?;
            Arc::clone(&guard.media_server)
        };

        let Some(media_url) = media_server.register_media_file(media_path)? else {
            return Err(WinThemeError::NotFound(format!(
                "live wallpaper media not found or unsupported: {media_path}"
            )));
        };
        let (kind, _) = classify_wallpaper_media(Path::new(media_path)).ok_or_else(|| {
            WinThemeError::InvalidInput(format!("unsupported live wallpaper format: {media_path}"))
        })?;
        media_server.set_active_media(&media_url, kind, fit_style);
        let player_url = media_server.build_player_url(&media_url, kind, fit_style);
        apply_live_wallpaper_on_desktop(&player_url)?;

        if let Ok(mut guard) = self.inner.lock() {
            guard.active_live_wallpaper = media_path.to_string();
        }
        Ok(())
    }

    fn set_last_auto_event(&self, message: &str) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.last_auto_event_message = message.to_string();
        }
    }
}

fn read_live_now() -> LiveSystemAppearance {
    let wallpaper = read_current_wallpaper_path();
    let on_battery = is_on_battery_power();
    let fullscreen = is_fullscreen_or_game_active();
    read_live_appearance_from_registry(wallpaper, on_battery, fullscreen)
}

fn sync_active_flag(list: &mut [WindowsBuiltinTheme], active_path: &str) {
    for item in list.iter_mut() {
        item.is_active = !active_path.is_empty()
            && item.file_path.eq_ignore_ascii_case(active_path.trim());
    }
}

fn normalize_compare_path(raw: &str) -> String {
    expand_windows_env_vars(raw.trim()).to_ascii_lowercase()
}

fn find_matching_custom_pair(
    custom_themes: &[CustomThemeRecord],
    current_wallpaper: &str,
    mode: ThemeMode,
) -> Option<(PersonalizeWriteSpec, String, WallpaperFitStyle)> {
    let curr_norm = normalize_compare_path(current_wallpaper);
    if curr_norm.is_empty() {
        return None;
    }
    let matched = custom_themes.iter().find(|item| {
        normalize_compare_path(&item.day_wallpaper_path) == curr_norm
            || normalize_compare_path(&item.night_wallpaper_path) == curr_norm
    })?;
    let target_wallpaper = select_custom_wallpaper(matched, mode).trim().to_string();
    if target_wallpaper.is_empty() {
        return None;
    }
    let spec = PersonalizeWriteSpec {
        system_mode: mode,
        app_mode: mode,
        accent_color_hex: matched.accent_color_hex.clone(),
        enable_transparency: matched.enable_transparency,
        color_prevalence: matched.color_prevalence,
        current_theme_path: None,
    };
    Some((spec, target_wallpaper, matched.wallpaper_style))
}

fn to_builtin_target_tuple(
    theme: &WindowsBuiltinTheme,
) -> (PersonalizeWriteSpec, String, WallpaperFitStyle) {
    let spec = PersonalizeWriteSpec {
        system_mode: theme.system_mode,
        app_mode: theme.app_mode,
        accent_color_hex: theme.accent_color_hex.clone(),
        enable_transparency: theme.enable_transparency,
        color_prevalence: theme.color_prevalence,
        current_theme_path: Some(theme.file_path.clone()),
    };
    (spec, theme.wallpaper_path.clone(), theme.wallpaper_style)
}

fn find_matching_builtin_for_mode(
    system_themes: &[WindowsBuiltinTheme],
    current_theme_path: &str,
    mode: ThemeMode,
) -> Option<(PersonalizeWriteSpec, String, WallpaperFitStyle)> {
    let curr_theme_norm = normalize_compare_path(current_theme_path);
    let user_theme_active = system_themes.iter().any(|item| {
        matches!(item.category, BuiltinThemeCategory::UserInstalled)
            && !curr_theme_norm.is_empty()
            && normalize_compare_path(&item.file_path) == curr_theme_norm
    });

    if user_theme_active {
        if let Some(paired) = system_themes.iter().find(|item| {
            matches!(item.category, BuiltinThemeCategory::UserInstalled)
                && item.system_mode == mode
                && !item.file_path.to_ascii_lowercase().ends_with("\\custom.theme")
                && !item.wallpaper_path.trim().is_empty()
        }) {
            return Some(to_builtin_target_tuple(paired));
        }
    }

    let default_suffix = match mode {
        ThemeMode::Light => "\\aero.theme",
        ThemeMode::Dark => "\\dark.theme",
    };
    if let Some(official) = system_themes.iter().find(|item| {
        matches!(item.category, BuiltinThemeCategory::System)
            && item.file_path.to_ascii_lowercase().ends_with(default_suffix)
            && !item.wallpaper_path.trim().is_empty()
    }) {
        return Some(to_builtin_target_tuple(official));
    }

    system_themes
        .iter()
        .find(|item| {
            matches!(item.category, BuiltinThemeCategory::System)
                && item.system_mode == mode
                && !item.is_slideshow
                && !item.wallpaper_path.trim().is_empty()
        })
        .map(to_builtin_target_tuple)
}

fn select_custom_wallpaper(record: &CustomThemeRecord, phase: ThemeMode) -> &str {
    match phase {
        ThemeMode::Light => {
            if !record.day_wallpaper_path.trim().is_empty() {
                &record.day_wallpaper_path
            } else {
                &record.night_wallpaper_path
            }
        }
        ThemeMode::Dark => {
            if !record.night_wallpaper_path.trim().is_empty() {
                &record.night_wallpaper_path
            } else {
                &record.day_wallpaper_path
            }
        }
    }
}

fn apply_spec_with_rollback(
    spec: &PersonalizeWriteSpec,
    wallpaper_path: &str,
    fit_style: WallpaperFitStyle,
    previous: &AppearanceSnapshot,
) -> Result<(), WinThemeError> {
    if let Err(err) = write_personalize_and_accent(spec) {
        let _ = apply_snapshot_raw(previous);
        return Err(err);
    }
    // Notify Explorer Taskbar immediately before 4K wallpaper transcoding begins.
    broadcast_theme_change();
    if let Err(err) = apply_wallpaper_and_broadcast(wallpaper_path, fit_style) {
        let _ = apply_snapshot_raw(previous);
        return Err(err);
    }
    Ok(())
}

fn apply_snapshot_raw(snapshot: &AppearanceSnapshot) -> Result<(), WinThemeError> {
    let spec = PersonalizeWriteSpec {
        system_mode: if snapshot.appearance.system_uses_light {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        },
        app_mode: if snapshot.appearance.apps_use_light {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        },
        accent_color_hex: snapshot.appearance.accent_color_hex.clone(),
        enable_transparency: snapshot.appearance.enable_transparency,
        color_prevalence: snapshot.appearance.color_prevalence,
        current_theme_path: None,
    };
    write_personalize_and_accent(&spec)?;
    broadcast_theme_change();
    apply_wallpaper_and_broadcast(&snapshot.appearance.current_wallpaper, WallpaperFitStyle::Fill)?;
    Ok(())
}

fn is_manual_override_active(
    ov: ManualPhaseOverride,
    now_ms: i64,
    current_phase: ThemeMode,
    battery_forces_dark: bool,
) -> bool {
    !battery_forces_dark && ov.phase == current_phase && now_ms < ov.expires_at_epoch_ms
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holds_manual_override_until_expiry_or_phase_change() {
        let ov = ManualPhaseOverride {
            phase: ThemeMode::Dark,
            expires_at_epoch_ms: 100_000,
        };
        assert!(is_manual_override_active(ov, 50_000, ThemeMode::Dark, false));
        assert!(!is_manual_override_active(ov, 100_000, ThemeMode::Dark, false));
        assert!(!is_manual_override_active(ov, 50_000, ThemeMode::Light, false));
        assert!(!is_manual_override_active(ov, 50_000, ThemeMode::Dark, true));
    }
}
