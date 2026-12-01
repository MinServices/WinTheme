use std::path::Path;

use rusqlite::{params, OptionalExtension, Row};
use wintheme_ipc::exclusion_rules::{normalize_and_validate_pattern, MatchKind};

use crate::domain::shell_models::{DockPosition, HookExclusionRule, HookExclusionUpsertInput, ShellSettings};
use crate::domain::{epoch_ms_now, iso8601_now, WinThemeError};

use super::schema_migration::open_sqlite_connection;

pub fn load_shell_settings(root_dir: &Path) -> Result<ShellSettings, WinThemeError> {
    let conn = open_sqlite_connection(root_dir)?;
    let row = conn
        .query_row(
            "SELECT glass_shell_enabled, window_chrome_hook_enabled, top_menubar_enabled,
                    dock_position, dock_icon_size, dock_magnification, dock_auto_hide, dock_smart_hide,
                    glass_refraction_strength, chrome_rounded_corners, dialog_theming_enabled,
                    game_mode_auto_pause, updated_at
             FROM shell_settings
             WHERE id = 1",
            [],
            map_shell_settings_row,
        )
        .optional()?;
    Ok(row.unwrap_or_default())
}

pub fn save_shell_settings(
    root_dir: &Path,
    mut settings: ShellSettings,
) -> Result<ShellSettings, WinThemeError> {
    settings.dock_icon_size = settings.dock_icon_size.clamp(32, 72);
    settings.glass_refraction_strength = settings.glass_refraction_strength.min(100);
    settings.updated_at = iso8601_now();
    let conn = open_sqlite_connection(root_dir)?;
    conn.execute(
        "INSERT INTO shell_settings (
            id, glass_shell_enabled, window_chrome_hook_enabled, top_menubar_enabled,
            dock_position, dock_icon_size, dock_magnification, dock_auto_hide, dock_smart_hide,
            glass_refraction_strength, chrome_rounded_corners, dialog_theming_enabled,
            game_mode_auto_pause, updated_at
         ) VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
         ON CONFLICT(id) DO UPDATE SET
            glass_shell_enabled = excluded.glass_shell_enabled,
            window_chrome_hook_enabled = excluded.window_chrome_hook_enabled,
            top_menubar_enabled = excluded.top_menubar_enabled,
            dock_position = excluded.dock_position,
            dock_icon_size = excluded.dock_icon_size,
            dock_magnification = excluded.dock_magnification,
            dock_auto_hide = excluded.dock_auto_hide,
            dock_smart_hide = excluded.dock_smart_hide,
            glass_refraction_strength = excluded.glass_refraction_strength,
            chrome_rounded_corners = excluded.chrome_rounded_corners,
            dialog_theming_enabled = excluded.dialog_theming_enabled,
            game_mode_auto_pause = excluded.game_mode_auto_pause,
            updated_at = excluded.updated_at",
        params![
            i64::from(settings.glass_shell_enabled),
            i64::from(settings.window_chrome_hook_enabled),
            i64::from(settings.top_menubar_enabled),
            dock_pos_to_sql(settings.dock_position),
            i64::from(settings.dock_icon_size),
            i64::from(settings.dock_magnification),
            i64::from(settings.dock_auto_hide),
            i64::from(settings.dock_smart_hide),
            i64::from(settings.glass_refraction_strength),
            i64::from(settings.chrome_rounded_corners),
            i64::from(settings.dialog_theming_enabled),
            i64::from(settings.game_mode_auto_pause),
            settings.updated_at,
        ],
    )?;
    Ok(settings)
}

pub fn list_hook_exclusions(root_dir: &Path) -> Result<Vec<HookExclusionRule>, WinThemeError> {
    let conn = open_sqlite_connection(root_dir)?;
    let mut stmt = conn.prepare(
        "SELECT id, match_kind, pattern, display_name, reason, enabled, is_preset, preset_group,
                created_at, updated_at
         FROM hook_exclusions
         ORDER BY is_preset ASC, created_at DESC, display_name ASC",
    )?;
    let rows = stmt.query_map([], map_exclusion_row)?;
    let mut list = Vec::new();
    for item in rows {
        list.push(item?);
    }
    Ok(list)
}

pub fn upsert_hook_exclusion(
    root_dir: &Path,
    input: HookExclusionUpsertInput,
) -> Result<HookExclusionRule, WinThemeError> {
    let normalized_pattern = normalize_and_validate_pattern(input.match_kind, &input.pattern)
        .map_err(|msg| WinThemeError::InvalidInput(msg.to_string()))?;

    let now = iso8601_now();
    let conn = open_sqlite_connection(root_dir)?;

    let existing_by_id = if let Some(ref id) = input.id {
        let trimmed = id.trim();
        if !trimmed.is_empty() {
            conn.query_row(
                "SELECT id, is_preset, preset_group, created_at FROM hook_exclusions WHERE id = ?1",
                params![trimmed],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, i64>(1)? != 0,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                    ))
                },
            )
            .optional()?
        } else {
            None
        }
    } else {
        None
    };

    let existing_match = if existing_by_id.is_none() {
        conn.query_row(
            "SELECT id, is_preset, preset_group, created_at FROM hook_exclusions
             WHERE match_kind = ?1 AND lower(pattern) = lower(?2)",
            params![match_kind_to_sql(input.match_kind), normalized_pattern],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)? != 0,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                ))
            },
        )
        .optional()?
    } else {
        None
    };

    let (rule_id, is_preset, preset_group, created_at) =
        existing_by_id.or(existing_match).unwrap_or_else(|| {
            let new_id = format!("excl-{}", epoch_ms_now());
            (new_id, false, "custom".to_string(), now.clone())
        });

    let display_name = if input.display_name.trim().is_empty() {
        normalized_pattern.clone()
    } else {
        input.display_name.trim().to_string()
    };
    let reason = input.reason.trim().to_string();

    conn.execute(
        "INSERT INTO hook_exclusions (
            id, match_kind, pattern, display_name, reason, enabled, is_preset, preset_group,
            created_at, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
         ON CONFLICT(id) DO UPDATE SET
            match_kind = excluded.match_kind,
            pattern = excluded.pattern,
            display_name = excluded.display_name,
            reason = excluded.reason,
            enabled = excluded.enabled,
            updated_at = excluded.updated_at",
        params![
            rule_id,
            match_kind_to_sql(input.match_kind),
            normalized_pattern,
            display_name,
            reason,
            i64::from(input.enabled),
            i64::from(is_preset),
            preset_group,
            created_at,
            now,
        ],
    )?;

    conn.query_row(
        "SELECT id, match_kind, pattern, display_name, reason, enabled, is_preset, preset_group,
                created_at, updated_at
         FROM hook_exclusions WHERE id = ?1",
        params![rule_id],
        map_exclusion_row,
    )
    .map_err(WinThemeError::from)
}

pub fn toggle_hook_exclusion(
    root_dir: &Path,
    id: &str,
    enabled: bool,
) -> Result<HookExclusionRule, WinThemeError> {
    let conn = open_sqlite_connection(root_dir)?;
    let now = iso8601_now();
    let changed = conn.execute(
        "UPDATE hook_exclusions SET enabled = ?1, updated_at = ?2 WHERE id = ?3",
        params![i64::from(enabled), now, id.trim()],
    )?;
    if changed == 0 {
        return Err(WinThemeError::NotFound(format!("exclusion rule {id}")));
    }
    conn.query_row(
        "SELECT id, match_kind, pattern, display_name, reason, enabled, is_preset, preset_group,
                created_at, updated_at
         FROM hook_exclusions WHERE id = ?1",
        params![id.trim()],
        map_exclusion_row,
    )
    .map_err(WinThemeError::from)
}

pub fn delete_hook_exclusion(root_dir: &Path, id: &str) -> Result<bool, WinThemeError> {
    let conn = open_sqlite_connection(root_dir)?;
    let changed = conn.execute(
        "DELETE FROM hook_exclusions WHERE id = ?1 AND is_preset = 0",
        params![id.trim()],
    )?;
    Ok(changed > 0)
}

fn map_shell_settings_row(row: &Row<'_>) -> rusqlite::Result<ShellSettings> {
    let pos_raw: String = row.get(3)?;
    let icon_raw: i64 = row.get(4)?;
    let refract_raw: i64 = row.get(8)?;
    Ok(ShellSettings {
        glass_shell_enabled: row.get::<_, i64>(0)? != 0,
        window_chrome_hook_enabled: row.get::<_, i64>(1)? != 0,
        top_menubar_enabled: row.get::<_, i64>(2)? != 0,
        dock_position: dock_pos_from_sql(&pos_raw),
        dock_icon_size: icon_raw.clamp(32, 72) as u8,
        dock_magnification: row.get::<_, i64>(5)? != 0,
        dock_auto_hide: row.get::<_, i64>(6)? != 0,
        dock_smart_hide: row.get::<_, i64>(7)? != 0,
        glass_refraction_strength: refract_raw.clamp(0, 100) as u8,
        chrome_rounded_corners: row.get::<_, i64>(9)? != 0,
        dialog_theming_enabled: row.get::<_, i64>(10)? != 0,
        game_mode_auto_pause: row.get::<_, i64>(11)? != 0,
        updated_at: row.get(12)?,
    })
}

fn map_exclusion_row(row: &Row<'_>) -> rusqlite::Result<HookExclusionRule> {
    let kind_raw: String = row.get(1)?;
    Ok(HookExclusionRule {
        id: row.get(0)?,
        match_kind: match_kind_from_sql(&kind_raw),
        pattern: row.get(2)?,
        display_name: row.get(3)?,
        reason: row.get(4)?,
        enabled: row.get::<_, i64>(5)? != 0,
        is_preset: row.get::<_, i64>(6)? != 0,
        preset_group: row.get(7)?,
        created_at: row.get(8)?,
        updated_at: row.get(9)?,
    })
}

fn dock_pos_to_sql(pos: DockPosition) -> &'static str {
    match pos {
        DockPosition::Bottom => "bottom",
        DockPosition::Left => "left",
        DockPosition::Right => "right",
    }
}

fn dock_pos_from_sql(raw: &str) -> DockPosition {
    match raw.trim().to_ascii_lowercase().as_str() {
        "left" => DockPosition::Left,
        "right" => DockPosition::Right,
        _ => DockPosition::Bottom,
    }
}

fn match_kind_to_sql(kind: MatchKind) -> &'static str {
    match kind {
        MatchKind::ProcessName => "process_name",
        MatchKind::ExactPath => "exact_path",
        MatchKind::FolderPrefix => "folder_prefix",
        MatchKind::WindowClass => "window_class",
    }
}

fn match_kind_from_sql(raw: &str) -> MatchKind {
    match raw.trim().to_ascii_lowercase().as_str() {
        "exact_path" => MatchKind::ExactPath,
        "folder_prefix" => MatchKind::FolderPrefix,
        "window_class" => MatchKind::WindowClass,
        _ => MatchKind::ProcessName,
    }
}
