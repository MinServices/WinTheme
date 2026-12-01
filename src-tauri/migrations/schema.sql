-- WinTheme Local Configuration Schema (schema_version = 9)
CREATE TABLE IF NOT EXISTS schema_migrations (
    schema_version INTEGER PRIMARY KEY,
    applied_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS custom_themes (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    system_mode TEXT NOT NULL CHECK (system_mode IN ('light', 'dark')),
    app_mode TEXT NOT NULL CHECK (app_mode IN ('light', 'dark')),
    accent_color_hex TEXT NOT NULL,
    enable_transparency INTEGER NOT NULL DEFAULT 1,
    color_prevalence INTEGER NOT NULL DEFAULT 0,
    day_wallpaper_path TEXT NOT NULL DEFAULT '',
    night_wallpaper_path TEXT NOT NULL DEFAULT '',
    wallpaper_style TEXT NOT NULL DEFAULT 'fit',
    cursor_scheme TEXT NOT NULL DEFAULT 'Windows Default',
    sound_scheme TEXT NOT NULL DEFAULT 'Windows Default',
    tags_json TEXT NOT NULL DEFAULT '[]',
    exported_theme_path TEXT NOT NULL DEFAULT '',
    glass_surface_style TEXT DEFAULT NULL,
    glass_frost INTEGER DEFAULT NULL,
    ui_palette TEXT DEFAULT NULL,
    windows_style_preset TEXT NOT NULL DEFAULT 'standard',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS theme_snapshots (
    snapshot_id TEXT PRIMARY KEY,
    reason TEXT NOT NULL,
    payload_json TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS auto_switch_schedules (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    enabled INTEGER NOT NULL DEFAULT 0,
    mode TEXT NOT NULL CHECK (mode IN ('off', 'sunset_sunrise', 'custom_time')),
    latitude REAL NOT NULL,
    longitude REAL NOT NULL,
    location_label TEXT NOT NULL,
    sunrise_offset_min INTEGER NOT NULL DEFAULT 0,
    sunset_offset_min INTEGER NOT NULL DEFAULT 0,
    light_time_hhmm TEXT NOT NULL,
    dark_time_hhmm TEXT NOT NULL,
    preferred_light_theme_id TEXT NOT NULL DEFAULT '',
    preferred_dark_theme_id TEXT NOT NULL DEFAULT '',
    pause_on_fullscreen INTEGER NOT NULL DEFAULT 1,
    dark_on_battery_saver INTEGER NOT NULL DEFAULT 0,
    paused_until_epoch_ms INTEGER NOT NULL DEFAULT 0,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS app_settings (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    schema_version INTEGER NOT NULL DEFAULT 10,
    start_with_windows INTEGER NOT NULL DEFAULT 0,
    start_minimized_to_tray INTEGER NOT NULL DEFAULT 1,
    close_to_tray INTEGER NOT NULL DEFAULT 1,
    language TEXT NOT NULL CHECK (language IN ('EN', 'VI')),
    ui_palette TEXT NOT NULL,
    app_theme_mode TEXT NOT NULL DEFAULT 'dark' CHECK (app_theme_mode IN ('light', 'dark')),
    auto_check_updates INTEGER NOT NULL DEFAULT 1,
    update_feed_url TEXT NOT NULL DEFAULT 'https://api.github.com/repos/MinServices/WinTheme/releases/latest',
    ui_surface_style TEXT NOT NULL DEFAULT 'solid' CHECK (ui_surface_style IN ('solid', 'liquid_glass', 'mica')),
    liquid_glass_frost INTEGER NOT NULL DEFAULT 52,
    anti_freeze_guard INTEGER NOT NULL DEFAULT 1,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS shell_settings (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    glass_shell_enabled INTEGER NOT NULL DEFAULT 0,
    window_chrome_hook_enabled INTEGER NOT NULL DEFAULT 0,
    top_menubar_enabled INTEGER NOT NULL DEFAULT 1,
    dock_position TEXT NOT NULL DEFAULT 'bottom' CHECK (dock_position IN ('bottom', 'left', 'right')),
    dock_icon_size INTEGER NOT NULL DEFAULT 48,
    dock_magnification INTEGER NOT NULL DEFAULT 0,
    dock_auto_hide INTEGER NOT NULL DEFAULT 0,
    dock_smart_hide INTEGER NOT NULL DEFAULT 1,
    glass_refraction_strength INTEGER NOT NULL DEFAULT 60,
    chrome_rounded_corners INTEGER NOT NULL DEFAULT 1,
    dialog_theming_enabled INTEGER NOT NULL DEFAULT 1,
    game_mode_auto_pause INTEGER NOT NULL DEFAULT 1,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS hook_exclusions (
    id TEXT PRIMARY KEY,
    match_kind TEXT NOT NULL CHECK (match_kind IN ('process_name', 'exact_path', 'folder_prefix', 'window_class')),
    pattern TEXT NOT NULL,
    display_name TEXT NOT NULL DEFAULT '',
    reason TEXT NOT NULL DEFAULT '',
    enabled INTEGER NOT NULL DEFAULT 1,
    is_preset INTEGER NOT NULL DEFAULT 0,
    preset_group TEXT NOT NULL DEFAULT 'custom',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
