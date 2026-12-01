use std::path::{Path, PathBuf};

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

use crate::domain::{iso8601_now, WinThemeError};

pub const SCHEMA_VERSION: u32 = 10;
const DB_FILE_NAME: &str = "wintheme.db";
const EMBEDDED_SCHEMA_SQL: &str = include_str!("../../../migrations/schema.sql");
const EMBEDDED_SEED_SQL: &str = include_str!("../../../migrations/seed_custom_themes.sql");
const SUPPORTED_MEDIA_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp", "gif", "mp4", "webm"];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SchemaStateMarker {
    schema_version: u32,
    applied_at: String,
    schema_checksum: String,
}

/// Resolves `%LOCALAPPDATA%\WinTheme` as the per-user isolated storage root.
pub fn default_wintheme_data_dir() -> PathBuf {
    if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
        let trimmed = local_app.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed).join("WinTheme");
        }
    }
    std::env::temp_dir().join("WinTheme")
}

/// Opens a configured SQLite connection to `wintheme.db` with WAL journaling enabled.
pub fn open_sqlite_connection(root_dir: &Path) -> Result<Connection, WinThemeError> {
    let db_path = root_dir.join(DB_FILE_NAME);
    let conn = Connection::open(db_path)?;
    conn.execute_batch(
        "PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA busy_timeout = 5000;",
    )?;
    Ok(conn)
}

/// Copies bundled 4K sample wallpapers into `%LOCALAPPDATA%\WinTheme\SampleWallpapers`.
pub fn sync_bundled_sample_wallpapers_to_localappdata(root_dir: &Path) {
    if root_dir != default_wintheme_data_dir() {
        return;
    }
    let target_dir = root_dir.join("SampleWallpapers");
    if std::fs::create_dir_all(&target_dir).is_err() {
        return;
    }

    for src_dir in candidate_sample_source_dirs() {
        if copy_sample_media_from_dir(&src_dir, &target_dir) > 0 {
            break;
        }
    }
}

fn copy_sample_media_from_dir(src_dir: &Path, target_dir: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(src_dir) else {
        return 0;
    };
    let mut copied_or_verified = 0usize;
    for entry in entries.flatten() {
        let src_path = entry.path();
        if !is_supported_sample_media_file(&src_path) {
            continue;
        }
        let dst_path = target_dir.join(entry.file_name());
        let src_len = std::fs::metadata(&src_path).map(|m| m.len()).unwrap_or(0);
        let dst_len = std::fs::metadata(&dst_path).map(|m| m.len()).unwrap_or(0);
        if src_len > 0 && src_len != dst_len && std::fs::copy(&src_path, &dst_path).is_err() {
            continue;
        }
        copied_or_verified += 1;
    }
    copied_or_verified
}

/// Initializes local directories, creates `wintheme.db`, runs migrations, and executes SQL seeds.
pub fn ensure_storage_schema_ready(root_dir: &Path) -> Result<(), WinThemeError> {
    std::fs::create_dir_all(root_dir)?;
    std::fs::create_dir_all(root_dir.join("Themes"))?;
    std::fs::create_dir_all(root_dir.join("Snapshots"))?;
    sync_bundled_sample_wallpapers_to_localappdata(root_dir);

    let schema_sql = load_and_sync_sql_file(root_dir, "schema.sql", EMBEDDED_SCHEMA_SQL)?;
    let seed_sql =
        load_and_sync_sql_file(root_dir, "seed_custom_themes.sql", EMBEDDED_SEED_SQL)?;
    write_schema_marker(root_dir, &schema_sql)?;

    let conn = open_sqlite_connection(root_dir)?;
    conn.execute_batch(&schema_sql)?;
    ensure_app_settings_columns(&conn);
    ensure_custom_themes_columns(&conn);

    let applied_version: u32 = conn
        .query_row(
            "SELECT COALESCE(MAX(schema_version), 0) FROM schema_migrations",
            [],
            |row| row.get(0),
        )
        .unwrap_or(0);
    let custom_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM custom_themes", [], |row| row.get(0))
        .unwrap_or(0);

    if applied_version < SCHEMA_VERSION || custom_count == 0 {
        run_seed_sql_migration(&conn, root_dir, &seed_sql)?;
        if applied_version == 0 {
            migrate_legacy_json_preferences(&conn, root_dir);
        }
        // Reset the short-lived v7 forced default back to Classic Solid so Liquid Glass stays opt-in.
        if applied_version == 7 {
            let _ = conn.execute(
                "UPDATE app_settings SET ui_surface_style = 'solid', schema_version = ?1 WHERE id = 1",
                params![SCHEMA_VERSION],
            );
        }
        let now = iso8601_now();
        conn.execute(
            "INSERT OR REPLACE INTO schema_migrations (schema_version, applied_at) VALUES (?1, ?2)",
            params![SCHEMA_VERSION, now],
        )?;
    }

    Ok(())
}

fn ensure_app_settings_columns(conn: &Connection) {
    let existing_cols: Vec<String> = conn
        .prepare("PRAGMA table_info(app_settings)")
        .and_then(|mut stmt| {
            let names = stmt.query_map([], |row| row.get::<_, String>(1))?;
            Ok(names.flatten().collect())
        })
        .unwrap_or_default();

    let has = |col: &str| existing_cols.iter().any(|name| name == col);

    if !has("app_theme_mode") {
        let _ = conn.execute(
            "ALTER TABLE app_settings ADD COLUMN app_theme_mode TEXT NOT NULL DEFAULT 'dark'",
            [],
        );
    }
    if !has("auto_check_updates") {
        let _ = conn.execute(
            "ALTER TABLE app_settings ADD COLUMN auto_check_updates INTEGER NOT NULL DEFAULT 1",
            [],
        );
    }
    if !has("update_feed_url") {
        let _ = conn.execute(
            "ALTER TABLE app_settings ADD COLUMN update_feed_url TEXT NOT NULL DEFAULT 'https://api.github.com/repos/MinServices/WinTheme/releases/latest'",
            [],
        );
    }
    if !has("ui_surface_style") {
        let _ = conn.execute(
            "ALTER TABLE app_settings ADD COLUMN ui_surface_style TEXT NOT NULL DEFAULT 'solid'",
            [],
        );
    }
    if !has("liquid_glass_frost") {
        let _ = conn.execute(
            "ALTER TABLE app_settings ADD COLUMN liquid_glass_frost INTEGER NOT NULL DEFAULT 52",
            [],
        );
    }
    if !has("anti_freeze_guard") {
        let _ = conn.execute(
            "ALTER TABLE app_settings ADD COLUMN anti_freeze_guard INTEGER NOT NULL DEFAULT 1",
            [],
        );
    }
}

fn ensure_custom_themes_columns(conn: &Connection) {
    let existing_cols: Vec<String> = conn
        .prepare("PRAGMA table_info(custom_themes)")
        .and_then(|mut stmt| {
            let names = stmt.query_map([], |row| row.get::<_, String>(1))?;
            Ok(names.flatten().collect())
        })
        .unwrap_or_default();

    let has = |col: &str| existing_cols.iter().any(|name| name == col);

    if !has("glass_surface_style") {
        let _ = conn.execute(
            "ALTER TABLE custom_themes ADD COLUMN glass_surface_style TEXT DEFAULT NULL",
            [],
        );
    }
    if !has("glass_frost") {
        let _ = conn.execute(
            "ALTER TABLE custom_themes ADD COLUMN glass_frost INTEGER DEFAULT NULL",
            [],
        );
    }
    if !has("ui_palette") {
        let _ = conn.execute(
            "ALTER TABLE custom_themes ADD COLUMN ui_palette TEXT DEFAULT NULL",
            [],
        );
    }
    if !has("windows_style_preset") {
        let _ = conn.execute(
            "ALTER TABLE custom_themes ADD COLUMN windows_style_preset TEXT NOT NULL DEFAULT 'standard'",
            [],
        );
    }
}

fn run_seed_sql_migration(
    conn: &Connection,
    root_dir: &Path,
    seed_sql: &str,
) -> Result<(), WinThemeError> {
    let sample_dir = resolve_best_sample_wallpapers_dir(root_dir);
    let escaped_dir = escape_sql_literal(&sample_dir.to_string_lossy());
    let now = iso8601_now();
    let rendered = seed_sql
        .replace("{{SAMPLE_DIR}}", &escaped_dir)
        .replace("{{NOW}}", &now);
    conn.execute_batch(&rendered)?;
    Ok(())
}

fn migrate_legacy_json_preferences(conn: &Connection, root_dir: &Path) {
    let settings_path = root_dir.join("app_settings.json");
    if let Ok(raw) = std::fs::read_to_string(&settings_path) {
        if let Ok(parsed) = serde_json::from_str::<crate::domain::settings_models::AppSettings>(&raw)
        {
            let lang = match parsed.language {
                crate::domain::settings_models::SupportedLanguage::En => "EN",
                crate::domain::settings_models::SupportedLanguage::Vi => "VI",
            };
            let palette = format!("{:?}", parsed.ui_palette).to_ascii_lowercase();
            let app_mode = match parsed.app_theme_mode {
                crate::domain::theme_models::ThemeMode::Light => "light",
                crate::domain::theme_models::ThemeMode::Dark => "dark",
            };
            let _ = conn.execute(
                "UPDATE app_settings SET start_with_windows = ?1, start_minimized_to_tray = ?2, close_to_tray = ?3, language = ?4, ui_palette = ?5, app_theme_mode = ?6 WHERE id = 1",
                params![
                    i64::from(parsed.start_with_windows),
                    i64::from(parsed.start_minimized_to_tray),
                    i64::from(parsed.close_to_tray),
                    lang,
                    palette,
                    app_mode,
                ],
            );
        }
    }

    let schedule_path = root_dir.join("schedule_config.json");
    if let Ok(raw) = std::fs::read_to_string(&schedule_path) {
        if let Ok(cfg) = serde_json::from_str::<crate::domain::schedule_models::AutoSwitchConfig>(&raw)
        {
            let mode = match cfg.mode {
                crate::domain::schedule_models::AutoSwitchMode::Off => "off",
                crate::domain::schedule_models::AutoSwitchMode::SunsetSunrise => "sunset_sunrise",
                crate::domain::schedule_models::AutoSwitchMode::CustomTime => "custom_time",
            };
            let _ = conn.execute(
                "UPDATE auto_switch_schedules SET enabled = ?1, mode = ?2, latitude = ?3, longitude = ?4, location_label = ?5, sunrise_offset_min = ?6, sunset_offset_min = ?7, light_time_hhmm = ?8, dark_time_hhmm = ?9, preferred_light_theme_id = ?10, preferred_dark_theme_id = ?11, pause_on_fullscreen = ?12, dark_on_battery_saver = ?13, paused_until_epoch_ms = ?14 WHERE id = 1",
                params![
                    i64::from(cfg.enabled),
                    mode,
                    cfg.latitude,
                    cfg.longitude,
                    cfg.location_label,
                    cfg.sunrise_offset_min,
                    cfg.sunset_offset_min,
                    cfg.light_time_hhmm,
                    cfg.dark_time_hhmm,
                    cfg.preferred_light_theme_id,
                    cfg.preferred_dark_theme_id,
                    i64::from(cfg.pause_on_fullscreen),
                    i64::from(cfg.dark_on_battery_saver),
                    cfg.paused_until_epoch_ms,
                ],
            );
        }
    }
}

fn is_supported_sample_media_file(path: &Path) -> bool {
    if !path.is_file() || path.is_symlink() {
        return false;
    }
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if name.contains("..") {
        return false;
    }
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    SUPPORTED_MEDIA_EXTENSIONS
        .iter()
        .any(|allowed| ext.eq_ignore_ascii_case(allowed))
}

fn dir_has_sample_media(dir: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    entries
        .flatten()
        .any(|entry| is_supported_sample_media_file(&entry.path()))
}

fn candidate_migration_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            dirs.push(exe_dir.join("migrations"));
            dirs.push(exe_dir.join("resources").join("migrations"));
        }
    }
    dirs.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("migrations"));
    dirs
}

fn load_and_sync_sql_file(
    root_dir: &Path,
    file_name: &str,
    fallback_sql: &str,
) -> Result<String, WinThemeError> {
    let external_sql = candidate_migration_dirs()
        .into_iter()
        .map(|dir| dir.join(file_name))
        .find(|p| p.is_file())
        .and_then(|p| std::fs::read_to_string(p).ok());

    let sql_content = external_sql.unwrap_or_else(|| fallback_sql.to_string());
    let target_path = root_dir.join(file_name);
    let existing = std::fs::read_to_string(&target_path).ok();
    if existing.as_deref() != Some(sql_content.as_str()) {
        std::fs::write(&target_path, &sql_content)?;
    }
    Ok(sql_content)
}

fn candidate_sample_source_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            dirs.push(exe_dir.join("SampleWallpapers"));
            dirs.push(exe_dir.join("resources").join("SampleWallpapers"));
        }
    }
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    dirs.push(manifest_dir.join("resources").join("SampleWallpapers"));
    dirs.push(manifest_dir.join("..").join("public").join("samples"));
    dirs
}

fn resolve_best_sample_wallpapers_dir(root_dir: &Path) -> PathBuf {
    let local_dir = root_dir.join("SampleWallpapers");
    if dir_has_sample_media(&local_dir) {
        return local_dir;
    }
    let default_dir = default_wintheme_data_dir().join("SampleWallpapers");
    if dir_has_sample_media(&default_dir) {
        return default_dir;
    }
    if let Some(found) = candidate_sample_source_dirs()
        .into_iter()
        .find(|dir| dir_has_sample_media(dir))
    {
        return found;
    }
    local_dir
}

fn escape_sql_literal(raw: &str) -> String {
    raw.replace('\'', "''")
}

fn write_schema_marker(root_dir: &Path, schema_sql: &str) -> Result<(), WinThemeError> {
    let marker_path = root_dir.join("schema_version.json");
    let checksum = fnv1a_hex(schema_sql.as_bytes());
    let needs_write = match std::fs::read_to_string(&marker_path) {
        Ok(raw) => serde_json::from_str::<SchemaStateMarker>(&raw)
            .map(|m| m.schema_version != SCHEMA_VERSION || m.schema_checksum != checksum)
            .unwrap_or(true),
        Err(_) => true,
    };
    if !needs_write {
        return Ok(());
    }
    let marker = SchemaStateMarker {
        schema_version: SCHEMA_VERSION,
        applied_at: iso8601_now(),
        schema_checksum: checksum,
    };
    let encoded = serde_json::to_string_pretty(&marker)?;
    std::fs::write(&marker_path, encoded)?;
    Ok(())
}

fn fnv1a_hex(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}
