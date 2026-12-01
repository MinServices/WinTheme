use crate::domain::settings_models::{SupportedLanguage, UiPaletteId, UiSurfaceStyle};
use crate::domain::theme_models::{
    CustomThemeUpsertInput, LiveSystemAppearance, ThemeMode, WallpaperFitStyle, WindowsGlassPreset,
};
use crate::test_support::{create_temp_test_dir, remove_temp_test_dir};

use super::custom_theme_store::CustomThemeStore;
use super::theme_pack_exporter::build_windows_theme_ini;

#[test]
fn initializes_schema_and_performs_custom_theme_crud_and_export() {
    let temp = create_temp_test_dir("custom_store");
    let store = CustomThemeStore::open(temp.clone()).expect("open store");

    assert!(temp.join("schema.sql").exists());
    assert!(temp.join("seed_custom_themes.sql").exists());
    assert!(temp.join("schema_version.json").exists());
    assert!(temp.join("wintheme.db").exists());

    let initial = store.list_custom_themes().expect("list seeded themes");
    assert_eq!(initial.len(), 19);
    assert!(initial
        .iter()
        .any(|item| item.id == "custom-glass-crystal-ocean"
            && item.windows_style_preset == WindowsGlassPreset::LiquidGlassFull
            && item.glass_surface_style == Some(UiSurfaceStyle::LiquidGlass)));
    assert!(initial
        .iter()
        .all(|item| !item.day_wallpaper_path.contains("{{SAMPLE_DIR}}")));

    let created = store
        .upsert_custom_theme(CustomThemeUpsertInput {
            id: None,
            name: "Nordic Slate".to_string(),
            description: "Clean nordic accent".to_string(),
            system_mode: ThemeMode::Dark,
            app_mode: ThemeMode::Light,
            accent_color_hex: "#38bdf8".to_string(),
            enable_transparency: true,
            color_prevalence: true,
            day_wallpaper_path: "C:\\Wallpapers\\day.jpg".to_string(),
            night_wallpaper_path: "C:\\Wallpapers\\night.jpg".to_string(),
            wallpaper_style: WallpaperFitStyle::Fit,
            cursor_scheme: "Windows Default".to_string(),
            sound_scheme: "Windows Default".to_string(),
            tags: vec!["nordic".to_string()],
            glass_surface_style: Some(UiSurfaceStyle::LiquidGlass),
            glass_frost: Some(150),
            ui_palette: Some(UiPaletteId::Ocean),
            windows_style_preset: WindowsGlassPreset::LiquidGlassFull,
        })
        .expect("create theme");

    assert_eq!(created.accent_color_hex, "#38BDF8");
    assert_eq!(created.glass_frost, Some(100));
    assert_eq!(created.ui_palette, Some(UiPaletteId::Ocean));
    assert_eq!(
        created.windows_style_preset,
        WindowsGlassPreset::LiquidGlassFull
    );

    let export_dir = temp.join("Exports");
    let exported = store
        .export_custom_theme(&created.id, Some(&export_dir))
        .expect("export theme");
    assert!(std::path::Path::new(&exported.exported_theme_path).exists());

    let day_ini = build_windows_theme_ini(&exported, ThemeMode::Light);
    assert!(day_ini.contains("Wallpaper=C:\\Wallpapers\\day.jpg"));
    assert!(day_ini.contains("SystemMode=Dark"));
    assert!(day_ini.contains("AppMode=Light"));
    assert!(day_ini.contains("ColorizationColor=0XC438BDF8"));

    let removed = store
        .delete_custom_themes(&[created.id.clone()])
        .expect("delete theme");
    assert_eq!(removed, 1);

    remove_temp_test_dir(&temp);
}

#[test]
fn saves_and_restores_atomic_appearance_snapshot() {
    let temp = create_temp_test_dir("snapshot_store");
    let store = CustomThemeStore::open(temp.clone()).expect("open store");

    let saved = store
        .save_snapshot(
            "before_apply_dark",
            LiveSystemAppearance {
                system_uses_light: true,
                apps_use_light: true,
                accent_color_hex: "#0078D4".to_string(),
                color_prevalence: false,
                enable_transparency: true,
                current_wallpaper: "C:\\Windows\\Web\\Wallpaper\\Windows\\img0.jpg".to_string(),
                current_theme_path: String::new(),
                taskbar_centered: false,
                on_battery: false,
                is_fullscreen_busy: false,
            },
        )
        .expect("save snapshot");

    let loaded = store
        .load_last_snapshot()
        .expect("load snapshot")
        .expect("snapshot exists");
    assert_eq!(loaded.snapshot_id, saved.snapshot_id);
    assert!(loaded.appearance.system_uses_light);
    assert_eq!(loaded.reason, "before_apply_dark");

    remove_temp_test_dir(&temp);
}

#[test]
fn rejects_traversal_in_custom_wallpaper_path() {
    let temp = create_temp_test_dir("unsafe_wallpaper");
    let store = CustomThemeStore::open(temp.clone()).expect("open store");

    let res = store.upsert_custom_theme(CustomThemeUpsertInput {
        id: None,
        name: "Bad Wallpaper".to_string(),
        description: String::new(),
        system_mode: ThemeMode::Dark,
        app_mode: ThemeMode::Dark,
        accent_color_hex: "#0078D4".to_string(),
        enable_transparency: true,
        color_prevalence: false,
        day_wallpaper_path: "C:\\Images\\..\\secret.png".to_string(),
        night_wallpaper_path: String::new(),
        wallpaper_style: WallpaperFitStyle::Fit,
        cursor_scheme: "Windows Default".to_string(),
        sound_scheme: "Windows Default".to_string(),
        tags: vec![],
        glass_surface_style: None,
        glass_frost: None,
        ui_palette: None,
        windows_style_preset: WindowsGlassPreset::Standard,
    });
    assert!(res.is_err());

    remove_temp_test_dir(&temp);
}

#[test]
fn persists_schedule_and_settings_in_sqlite_database() {
    use crate::domain::schedule_models::AutoSwitchMode;

    let temp = create_temp_test_dir("sqlite_prefs");
    let store = CustomThemeStore::open(temp.clone()).expect("open sqlite store");

    let mut cfg = store.load_schedule().expect("load default schedule");
    cfg.enabled = true;
    cfg.mode = AutoSwitchMode::CustomTime;
    cfg.light_time_hhmm = "07:15".to_string();
    cfg.dark_time_hhmm = "19:45".to_string();
    let saved_cfg = store.save_schedule(cfg).expect("save schedule");
    assert_eq!(saved_cfg.light_time_hhmm, "07:15");

    let reloaded_cfg = store.load_schedule().expect("reload schedule");
    assert!(reloaded_cfg.enabled);
    assert_eq!(reloaded_cfg.mode, AutoSwitchMode::CustomTime);
    assert_eq!(reloaded_cfg.dark_time_hhmm, "19:45");

    let mut prefs = store.load_settings().expect("load default settings");
    assert_eq!(prefs.ui_surface_style, UiSurfaceStyle::Solid);
    assert_eq!(prefs.liquid_glass_frost, 52);
    assert!(prefs.anti_freeze_guard);
    prefs.language = SupportedLanguage::En;
    prefs.ui_palette = UiPaletteId::Ocean;
    prefs.app_theme_mode = ThemeMode::Light;
    prefs.auto_check_updates = false;
    prefs.ui_surface_style = UiSurfaceStyle::Mica;
    prefs.liquid_glass_frost = 145;
    prefs.anti_freeze_guard = false;
    let _ = store.save_settings(prefs).expect("save settings");

    let reloaded_prefs = store.load_settings().expect("reload settings");
    assert_eq!(reloaded_prefs.language, SupportedLanguage::En);
    assert_eq!(reloaded_prefs.ui_palette, UiPaletteId::Ocean);
    assert_eq!(reloaded_prefs.app_theme_mode, ThemeMode::Light);
    assert!(!reloaded_prefs.auto_check_updates);
    assert_eq!(reloaded_prefs.ui_surface_style, UiSurfaceStyle::Mica);
    assert_eq!(reloaded_prefs.liquid_glass_frost, 100);
    assert!(!reloaded_prefs.anti_freeze_guard);
    assert_eq!(
        reloaded_prefs.update_feed_url,
        crate::domain::settings_models::DEFAULT_GITHUB_RELEASE_URL
    );

    remove_temp_test_dir(&temp);
}

#[test]
fn migrates_v7_forced_liquid_glass_default_back_to_solid() {
    let temp = create_temp_test_dir("migrate_v7_to_v8");
    {
        let store = CustomThemeStore::open(temp.clone()).expect("init store");
        let mut settings = store.load_settings().expect("load initial settings");
        settings.ui_surface_style = UiSurfaceStyle::LiquidGlass;
        let _ = store.save_settings(settings).expect("persist liquid_glass");
    }

    let conn =
        super::schema_migration::open_sqlite_connection(&temp).expect("open raw sqlite db");
    conn.execute("DELETE FROM schema_migrations WHERE schema_version >= 8", [])
        .expect("remove v8 migration row");
    conn.execute(
        "UPDATE app_settings SET schema_version = 7, ui_surface_style = 'liquid_glass' WHERE id = 1",
        [],
    )
    .expect("simulate v7 row state");
    conn.execute(
        "INSERT OR REPLACE INTO schema_migrations (schema_version, applied_at) VALUES (7, '2026-12-01T00:00:00Z')",
        [],
    )
    .expect("seed v7 migration row");
    drop(conn);

    let reopened = CustomThemeStore::open(temp.clone()).expect("reopen upgraded store");
    let upgraded = reopened.load_settings().expect("load migrated settings");
    assert_eq!(upgraded.ui_surface_style, UiSurfaceStyle::Solid);
    assert_eq!(
        upgraded.schema_version,
        super::schema_migration::SCHEMA_VERSION
    );

    remove_temp_test_dir(&temp);
}
