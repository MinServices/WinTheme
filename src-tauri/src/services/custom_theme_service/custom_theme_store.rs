use std::path::{Path, PathBuf};

use rusqlite::{params, OptionalExtension, Row};

use crate::domain::schedule_models::{AutoSwitchConfig, AutoSwitchMode};
use crate::domain::settings_models::{
    AppSettings, SupportedLanguage, UiPaletteId, UiSurfaceStyle,
};
use crate::domain::theme_models::{
    AppearanceSnapshot, BuiltinThemeCategory, CustomThemeRecord, CustomThemeUpsertInput,
    LiveSystemAppearance, ThemeMode, WallpaperFitStyle, WindowsGlassPreset,
};
use crate::domain::{epoch_ms_now, iso8601_now, WinThemeError};
use crate::services::system_theme_service::{
    decode_theme_file_bytes, parse_theme_ini_content, validate_safe_file_path,
};
use crate::services::win32_appearance_service::parse_hex_rgb;

use super::schema_migration::{ensure_storage_schema_ready, open_sqlite_connection, SCHEMA_VERSION};
use super::theme_pack_exporter::export_custom_theme_to_dir;

const CUSTOM_THEME_SELECT_SQL: &str =
    "SELECT id, name, description, system_mode, app_mode, accent_color_hex, enable_transparency,
            color_prevalence, day_wallpaper_path, night_wallpaper_path, wallpaper_style,
            cursor_scheme, sound_scheme, tags_json, exported_theme_path,
            glass_surface_style, glass_frost, ui_palette, windows_style_preset,
            created_at, updated_at
     FROM custom_themes";

/// SQLite-backed repository managing custom themes, auto-switch schedule, app settings, and snapshots.
#[derive(Debug, Clone)]
pub struct CustomThemeStore {
    root_dir: PathBuf,
}

impl CustomThemeStore {
    /// Initializes SQLite schema + seed data in `root_dir/wintheme.db` and returns a store handle.
    pub fn open(root_dir: PathBuf) -> Result<Self, WinThemeError> {
        ensure_storage_schema_ready(&root_dir)?;
        Ok(Self { root_dir })
    }

    pub fn root_dir(&self) -> &Path {
        &self.root_dir
    }

    pub fn list_custom_themes(&self) -> Result<Vec<CustomThemeRecord>, WinThemeError> {
        let conn = open_sqlite_connection(&self.root_dir)?;
        let query = format!("{CUSTOM_THEME_SELECT_SQL} ORDER BY updated_at DESC, rowid ASC");
        let mut stmt = conn.prepare(&query)?;
        let rows = stmt.query_map([], map_custom_theme_row)?;

        let mut list = Vec::new();
        for row in rows {
            list.push(row?);
        }
        Ok(list)
    }

    pub fn get_custom_theme(&self, id: &str) -> Result<Option<CustomThemeRecord>, WinThemeError> {
        let conn = open_sqlite_connection(&self.root_dir)?;
        let query = format!("{CUSTOM_THEME_SELECT_SQL} WHERE id = ?1");
        let found = conn
            .query_row(&query, params![id], map_custom_theme_row)
            .optional()?;
        Ok(found)
    }

    pub fn upsert_custom_theme(
        &self,
        input: CustomThemeUpsertInput,
    ) -> Result<CustomThemeRecord, WinThemeError> {
        let clean_name = input.name.trim().to_string();
        if clean_name.is_empty() || clean_name.len() > 80 {
            return Err(WinThemeError::InvalidInput(
                "theme name must be between 1 and 80 characters".to_string(),
            ));
        }
        let _ = parse_hex_rgb(&input.accent_color_hex)?;

        if !input.day_wallpaper_path.trim().is_empty() {
            let _ = validate_safe_file_path(Path::new(input.day_wallpaper_path.trim()))?;
        }
        if !input.night_wallpaper_path.trim().is_empty() {
            let _ = validate_safe_file_path(Path::new(input.night_wallpaper_path.trim()))?;
        }

        let target_id = input
            .id
            .as_deref()
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| format!("custom-{}", epoch_ms_now()));
        let now = iso8601_now();
        let accent = normalize_hex(&input.accent_color_hex);
        let tags_json = serde_json::to_string(&input.tags)?;
        let glass_surface_sql = input.glass_surface_style.map(surface_style_to_sql);
        let glass_frost_sql = input.glass_frost.map(|v| i64::from(v.min(100)));
        let ui_palette_sql = input.ui_palette.map(palette_to_sql);
        let preset_sql = windows_preset_to_sql(input.windows_style_preset);

        let conn = open_sqlite_connection(&self.root_dir)?;
        conn.execute(
            "INSERT INTO custom_themes (
                id, name, description, system_mode, app_mode, accent_color_hex,
                enable_transparency, color_prevalence, day_wallpaper_path, night_wallpaper_path,
                wallpaper_style, cursor_scheme, sound_scheme, tags_json, exported_theme_path,
                glass_surface_style, glass_frost, ui_palette, windows_style_preset,
                created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, '', ?15, ?16, ?17, ?18, ?19, ?20)
             ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                description = excluded.description,
                system_mode = excluded.system_mode,
                app_mode = excluded.app_mode,
                accent_color_hex = excluded.accent_color_hex,
                enable_transparency = excluded.enable_transparency,
                color_prevalence = excluded.color_prevalence,
                day_wallpaper_path = excluded.day_wallpaper_path,
                night_wallpaper_path = excluded.night_wallpaper_path,
                wallpaper_style = excluded.wallpaper_style,
                cursor_scheme = excluded.cursor_scheme,
                sound_scheme = excluded.sound_scheme,
                tags_json = excluded.tags_json,
                glass_surface_style = excluded.glass_surface_style,
                glass_frost = excluded.glass_frost,
                ui_palette = excluded.ui_palette,
                windows_style_preset = excluded.windows_style_preset,
                updated_at = excluded.updated_at",
            params![
                target_id,
                clean_name,
                input.description.trim(),
                mode_to_sql(input.system_mode),
                mode_to_sql(input.app_mode),
                accent,
                i64::from(input.enable_transparency),
                i64::from(input.color_prevalence),
                input.day_wallpaper_path.trim(),
                input.night_wallpaper_path.trim(),
                fit_to_sql(input.wallpaper_style),
                input.cursor_scheme,
                input.sound_scheme,
                tags_json,
                glass_surface_sql,
                glass_frost_sql,
                ui_palette_sql,
                preset_sql,
                now,
                now,
            ],
        )?;

        self.get_custom_theme(&target_id)?
            .ok_or_else(|| WinThemeError::NotFound(format!("custom theme {target_id}")))
    }

    pub fn delete_custom_themes(&self, ids: &[String]) -> Result<usize, WinThemeError> {
        if ids.is_empty() {
            return Ok(0);
        }
        let mut conn = open_sqlite_connection(&self.root_dir)?;
        let tx = conn.transaction()?;
        let mut removed = 0usize;
        {
            let mut stmt = tx.prepare("DELETE FROM custom_themes WHERE id = ?1")?;
            for id in ids {
                removed = removed.saturating_add(stmt.execute(params![id])?);
            }
        }
        tx.commit()?;
        Ok(removed)
    }

    pub fn export_custom_theme(
        &self,
        id: &str,
        target_dir: Option<&Path>,
    ) -> Result<CustomThemeRecord, WinThemeError> {
        let mut target = self
            .get_custom_theme(id)?
            .ok_or_else(|| WinThemeError::NotFound(format!("custom theme {id}")))?;
        let exported = export_custom_theme_to_dir(&target, target_dir)?;
        target.exported_theme_path = exported.to_string_lossy().to_string();
        target.updated_at = iso8601_now();

        let conn = open_sqlite_connection(&self.root_dir)?;
        conn.execute(
            "UPDATE custom_themes SET exported_theme_path = ?1, updated_at = ?2 WHERE id = ?3",
            params![target.exported_theme_path, target.updated_at, id],
        )?;
        Ok(target)
    }

    pub fn import_windows_theme_file(
        &self,
        file_path: &Path,
    ) -> Result<CustomThemeRecord, WinThemeError> {
        let safe = validate_safe_file_path(file_path)?;
        if !safe.exists() {
            return Err(WinThemeError::NotFound(format!(
                "theme file does not exist: {}",
                safe.display()
            )));
        }
        let bytes = std::fs::read(&safe)?;
        let decoded = decode_theme_file_bytes(&bytes);
        let parsed = parse_theme_ini_content(&decoded, &safe, BuiltinThemeCategory::UserInstalled, "");

        self.upsert_custom_theme(CustomThemeUpsertInput {
            id: None,
            name: parsed.name,
            description: format!("Imported from {}", safe.display()),
            system_mode: parsed.system_mode,
            app_mode: parsed.app_mode,
            accent_color_hex: parsed.accent_color_hex,
            enable_transparency: parsed.enable_transparency,
            color_prevalence: parsed.color_prevalence,
            day_wallpaper_path: parsed.wallpaper_path.clone(),
            night_wallpaper_path: parsed.wallpaper_path,
            wallpaper_style: parsed.wallpaper_style,
            cursor_scheme: parsed.cursor_scheme,
            sound_scheme: parsed.sound_scheme,
            tags: vec!["imported".to_string()],
            glass_surface_style: None,
            glass_frost: None,
            ui_palette: None,
            windows_style_preset: WindowsGlassPreset::Standard,
        })
    }

    pub fn load_schedule(&self) -> Result<AutoSwitchConfig, WinThemeError> {
        let conn = open_sqlite_connection(&self.root_dir)?;
        let row = conn
            .query_row(
                "SELECT enabled, mode, latitude, longitude, location_label, sunrise_offset_min,
                        sunset_offset_min, light_time_hhmm, dark_time_hhmm,
                        preferred_light_theme_id, preferred_dark_theme_id, pause_on_fullscreen,
                        dark_on_battery_saver, paused_until_epoch_ms, updated_at
                 FROM auto_switch_schedules
                 WHERE id = 1",
                [],
                map_schedule_row,
            )
            .optional()?;
        Ok(row.unwrap_or_default())
    }

    pub fn save_schedule(&self, mut config: AutoSwitchConfig) -> Result<AutoSwitchConfig, WinThemeError> {
        if !(-90.0..=90.0).contains(&config.latitude) || !(-180.0..=180.0).contains(&config.longitude) {
            return Err(WinThemeError::InvalidInput(
                "latitude/longitude out of bounds".to_string(),
            ));
        }
        config.updated_at = iso8601_now();
        let conn = open_sqlite_connection(&self.root_dir)?;
        conn.execute(
            "INSERT INTO auto_switch_schedules (
                id, enabled, mode, latitude, longitude, location_label, sunrise_offset_min,
                sunset_offset_min, light_time_hhmm, dark_time_hhmm, preferred_light_theme_id,
                preferred_dark_theme_id, pause_on_fullscreen, dark_on_battery_saver,
                paused_until_epoch_ms, updated_at
             ) VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
             ON CONFLICT(id) DO UPDATE SET
                enabled = excluded.enabled,
                mode = excluded.mode,
                latitude = excluded.latitude,
                longitude = excluded.longitude,
                location_label = excluded.location_label,
                sunrise_offset_min = excluded.sunrise_offset_min,
                sunset_offset_min = excluded.sunset_offset_min,
                light_time_hhmm = excluded.light_time_hhmm,
                dark_time_hhmm = excluded.dark_time_hhmm,
                preferred_light_theme_id = excluded.preferred_light_theme_id,
                preferred_dark_theme_id = excluded.preferred_dark_theme_id,
                pause_on_fullscreen = excluded.pause_on_fullscreen,
                dark_on_battery_saver = excluded.dark_on_battery_saver,
                paused_until_epoch_ms = excluded.paused_until_epoch_ms,
                updated_at = excluded.updated_at",
            params![
                i64::from(config.enabled),
                auto_mode_to_sql(config.mode),
                config.latitude,
                config.longitude,
                config.location_label,
                config.sunrise_offset_min,
                config.sunset_offset_min,
                config.light_time_hhmm,
                config.dark_time_hhmm,
                config.preferred_light_theme_id,
                config.preferred_dark_theme_id,
                i64::from(config.pause_on_fullscreen),
                i64::from(config.dark_on_battery_saver),
                config.paused_until_epoch_ms,
                config.updated_at,
            ],
        )?;
        Ok(config)
    }

    pub fn load_settings(&self) -> Result<AppSettings, WinThemeError> {
        let conn = open_sqlite_connection(&self.root_dir)?;
        let row = conn
            .query_row(
                "SELECT schema_version, start_with_windows, start_minimized_to_tray, close_to_tray,
                        language, ui_palette, app_theme_mode, auto_check_updates, update_feed_url,
                        ui_surface_style, liquid_glass_frost, anti_freeze_guard, updated_at
                 FROM app_settings
                 WHERE id = 1",
                [],
                map_settings_row,
            )
            .optional()?;
        Ok(row.unwrap_or_default())
    }

    pub fn save_settings(&self, mut settings: AppSettings) -> Result<AppSettings, WinThemeError> {
        settings.schema_version = SCHEMA_VERSION;
        settings.update_feed_url =
            crate::domain::settings_models::DEFAULT_GITHUB_RELEASE_URL.to_string();
        settings.liquid_glass_frost = settings.liquid_glass_frost.min(100);
        settings.updated_at = iso8601_now();
        let conn = open_sqlite_connection(&self.root_dir)?;
        conn.execute(
            "INSERT INTO app_settings (
                id, schema_version, start_with_windows, start_minimized_to_tray, close_to_tray,
                language, ui_palette, app_theme_mode, auto_check_updates, update_feed_url,
                ui_surface_style, liquid_glass_frost, anti_freeze_guard, updated_at
             ) VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
             ON CONFLICT(id) DO UPDATE SET
                schema_version = excluded.schema_version,
                start_with_windows = excluded.start_with_windows,
                start_minimized_to_tray = excluded.start_minimized_to_tray,
                close_to_tray = excluded.close_to_tray,
                language = excluded.language,
                ui_palette = excluded.ui_palette,
                app_theme_mode = excluded.app_theme_mode,
                auto_check_updates = excluded.auto_check_updates,
                update_feed_url = excluded.update_feed_url,
                ui_surface_style = excluded.ui_surface_style,
                liquid_glass_frost = excluded.liquid_glass_frost,
                anti_freeze_guard = excluded.anti_freeze_guard,
                updated_at = excluded.updated_at",
            params![
                settings.schema_version,
                i64::from(settings.start_with_windows),
                i64::from(settings.start_minimized_to_tray),
                i64::from(settings.close_to_tray),
                lang_to_sql(settings.language),
                palette_to_sql(settings.ui_palette),
                mode_to_sql(settings.app_theme_mode),
                i64::from(settings.auto_check_updates),
                settings.update_feed_url,
                surface_style_to_sql(settings.ui_surface_style),
                i64::from(settings.liquid_glass_frost),
                i64::from(settings.anti_freeze_guard),
                settings.updated_at,
            ],
        )?;
        Ok(settings)
    }

    pub fn load_last_snapshot(&self) -> Result<Option<AppearanceSnapshot>, WinThemeError> {
        let conn = open_sqlite_connection(&self.root_dir)?;
        let row = conn
            .query_row(
                "SELECT snapshot_id, reason, payload_json, created_at
                 FROM theme_snapshots
                 ORDER BY created_at DESC, rowid DESC
                 LIMIT 1",
                [],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                    ))
                },
            )
            .optional()?;

        let Some((snapshot_id, reason, payload_json, created_at)) = row else {
            return Ok(None);
        };
        let appearance: LiveSystemAppearance = serde_json::from_str(&payload_json)?;
        Ok(Some(AppearanceSnapshot {
            snapshot_id,
            created_at,
            reason,
            appearance,
        }))
    }

    pub fn save_snapshot(
        &self,
        reason: &str,
        appearance: LiveSystemAppearance,
    ) -> Result<AppearanceSnapshot, WinThemeError> {
        let snap = AppearanceSnapshot {
            snapshot_id: format!("snap-{}", epoch_ms_now()),
            created_at: iso8601_now(),
            reason: reason.to_string(),
            appearance,
        };
        let payload_json = serde_json::to_string(&snap.appearance)?;
        let conn = open_sqlite_connection(&self.root_dir)?;
        conn.execute(
            "INSERT OR REPLACE INTO theme_snapshots (snapshot_id, reason, payload_json, created_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![snap.snapshot_id, snap.reason, payload_json, snap.created_at],
        )?;
        Ok(snap)
    }
}

fn map_custom_theme_row(row: &Row<'_>) -> rusqlite::Result<CustomThemeRecord> {
    let sys_raw: String = row.get(3)?;
    let app_raw: String = row.get(4)?;
    let fit_raw: String = row.get(10)?;
    let tags_raw: String = row.get(13)?;
    let glass_surface_raw: Option<String> = row.get(15)?;
    let glass_frost_raw: Option<i64> = row.get(16)?;
    let ui_palette_raw: Option<String> = row.get(17)?;
    let preset_raw: String = row.get(18)?;

    Ok(CustomThemeRecord {
        id: row.get(0)?,
        name: row.get(1)?,
        description: row.get(2)?,
        system_mode: mode_from_sql(&sys_raw),
        app_mode: mode_from_sql(&app_raw),
        accent_color_hex: row.get(5)?,
        enable_transparency: row.get::<_, i64>(6)? != 0,
        color_prevalence: row.get::<_, i64>(7)? != 0,
        day_wallpaper_path: row.get(8)?,
        night_wallpaper_path: row.get(9)?,
        wallpaper_style: fit_from_sql(&fit_raw),
        cursor_scheme: row.get(11)?,
        sound_scheme: row.get(12)?,
        tags: serde_json::from_str(&tags_raw).unwrap_or_default(),
        exported_theme_path: row.get(14)?,
        glass_surface_style: glass_surface_raw.as_deref().map(surface_style_from_sql),
        glass_frost: glass_frost_raw.map(|v| v.clamp(0, 100) as u8),
        ui_palette: ui_palette_raw.as_deref().map(palette_from_sql),
        windows_style_preset: windows_preset_from_sql(&preset_raw),
        created_at: row.get(19)?,
        updated_at: row.get(20)?,
    })
}

fn map_schedule_row(row: &Row<'_>) -> rusqlite::Result<AutoSwitchConfig> {
    let mode_raw: String = row.get(1)?;
    Ok(AutoSwitchConfig {
        enabled: row.get::<_, i64>(0)? != 0,
        mode: auto_mode_from_sql(&mode_raw),
        latitude: row.get(2)?,
        longitude: row.get(3)?,
        location_label: row.get(4)?,
        sunrise_offset_min: row.get(5)?,
        sunset_offset_min: row.get(6)?,
        light_time_hhmm: row.get(7)?,
        dark_time_hhmm: row.get(8)?,
        preferred_light_theme_id: row.get(9)?,
        preferred_dark_theme_id: row.get(10)?,
        pause_on_fullscreen: row.get::<_, i64>(11)? != 0,
        dark_on_battery_saver: row.get::<_, i64>(12)? != 0,
        paused_until_epoch_ms: row.get(13)?,
        updated_at: row.get(14)?,
    })
}

fn map_settings_row(row: &Row<'_>) -> rusqlite::Result<AppSettings> {
    let lang_raw: String = row.get(4)?;
    let palette_raw: String = row.get(5)?;
    let app_mode_raw: String = row.get(6)?;
    let feed_raw: String = row.get(8)?;
    let surface_raw: String = row.get(9)?;
    let frost_raw: i64 = row.get(10)?;
    let anti_freeze_raw: i64 = row.get(11)?;
    let feed_url = if feed_raw.trim().is_empty() {
        crate::domain::settings_models::DEFAULT_GITHUB_RELEASE_URL.to_string()
    } else {
        feed_raw
    };
    Ok(AppSettings {
        schema_version: row.get(0)?,
        start_with_windows: row.get::<_, i64>(1)? != 0,
        start_minimized_to_tray: row.get::<_, i64>(2)? != 0,
        close_to_tray: row.get::<_, i64>(3)? != 0,
        language: lang_from_sql(&lang_raw),
        ui_palette: palette_from_sql(&palette_raw),
        app_theme_mode: mode_from_sql(&app_mode_raw),
        auto_check_updates: row.get::<_, i64>(7)? != 0,
        update_feed_url: feed_url,
        ui_surface_style: surface_style_from_sql(&surface_raw),
        liquid_glass_frost: frost_raw.clamp(0, 100) as u8,
        anti_freeze_guard: anti_freeze_raw != 0,
        updated_at: row.get(12)?,
    })
}

fn mode_to_sql(mode: ThemeMode) -> &'static str {
    match mode {
        ThemeMode::Light => "light",
        ThemeMode::Dark => "dark",
    }
}

fn mode_from_sql(raw: &str) -> ThemeMode {
    if raw.eq_ignore_ascii_case("light") {
        ThemeMode::Light
    } else {
        ThemeMode::Dark
    }
}

fn fit_to_sql(style: WallpaperFitStyle) -> &'static str {
    match style {
        WallpaperFitStyle::Fill => "fill",
        WallpaperFitStyle::Fit => "fit",
        WallpaperFitStyle::Stretch => "stretch",
        WallpaperFitStyle::Tile => "tile",
        WallpaperFitStyle::Center => "center",
        WallpaperFitStyle::Span => "span",
    }
}

fn fit_from_sql(raw: &str) -> WallpaperFitStyle {
    match raw.trim().to_ascii_lowercase().as_str() {
        "fill" => WallpaperFitStyle::Fill,
        "stretch" => WallpaperFitStyle::Stretch,
        "tile" => WallpaperFitStyle::Tile,
        "center" => WallpaperFitStyle::Center,
        "span" => WallpaperFitStyle::Span,
        _ => WallpaperFitStyle::Fit,
    }
}

fn auto_mode_to_sql(mode: AutoSwitchMode) -> &'static str {
    match mode {
        AutoSwitchMode::Off => "off",
        AutoSwitchMode::SunsetSunrise => "sunset_sunrise",
        AutoSwitchMode::CustomTime => "custom_time",
    }
}

fn auto_mode_from_sql(raw: &str) -> AutoSwitchMode {
    match raw.trim().to_ascii_lowercase().as_str() {
        "off" => AutoSwitchMode::Off,
        "custom_time" => AutoSwitchMode::CustomTime,
        _ => AutoSwitchMode::SunsetSunrise,
    }
}

fn lang_to_sql(lang: SupportedLanguage) -> &'static str {
    match lang {
        SupportedLanguage::En => "EN",
        SupportedLanguage::Vi => "VI",
    }
}

fn lang_from_sql(raw: &str) -> SupportedLanguage {
    if raw.eq_ignore_ascii_case("EN") {
        SupportedLanguage::En
    } else {
        SupportedLanguage::Vi
    }
}

fn palette_to_sql(palette: UiPaletteId) -> &'static str {
    match palette {
        UiPaletteId::Default => "default",
        UiPaletteId::Ocean => "ocean",
        UiPaletteId::Emerald => "emerald",
        UiPaletteId::Amber => "amber",
        UiPaletteId::Violet => "violet",
    }
}

fn palette_from_sql(raw: &str) -> UiPaletteId {
    match raw.trim().to_ascii_lowercase().as_str() {
        "ocean" => UiPaletteId::Ocean,
        "emerald" => UiPaletteId::Emerald,
        "amber" => UiPaletteId::Amber,
        "violet" => UiPaletteId::Violet,
        _ => UiPaletteId::Default,
    }
}

fn surface_style_to_sql(surface: UiSurfaceStyle) -> &'static str {
    match surface {
        UiSurfaceStyle::Solid => "solid",
        UiSurfaceStyle::LiquidGlass => "liquid_glass",
        UiSurfaceStyle::Mica => "mica",
    }
}

fn surface_style_from_sql(raw: &str) -> UiSurfaceStyle {
    match raw.trim().to_ascii_lowercase().as_str() {
        "liquid_glass" => UiSurfaceStyle::LiquidGlass,
        "mica" => UiSurfaceStyle::Mica,
        _ => UiSurfaceStyle::Solid,
    }
}

fn windows_preset_to_sql(preset: WindowsGlassPreset) -> &'static str {
    match preset {
        WindowsGlassPreset::Standard => "standard",
        WindowsGlassPreset::LiquidGlassFull => "liquid_glass_full",
    }
}

fn windows_preset_from_sql(raw: &str) -> WindowsGlassPreset {
    if raw.trim().eq_ignore_ascii_case("liquid_glass_full") {
        WindowsGlassPreset::LiquidGlassFull
    } else {
        WindowsGlassPreset::Standard
    }
}

fn normalize_hex(raw: &str) -> String {
    let clean = raw.trim().trim_start_matches('#').to_ascii_uppercase();
    format!("#{clean}")
}
