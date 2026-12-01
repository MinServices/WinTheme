use wintheme_ipc::exclusion_rules::MatchKind;

use crate::domain::shell_models::{DockPosition, HookExclusionUpsertInput};
use crate::test_support::{create_temp_test_dir, remove_temp_test_dir};

use super::custom_theme_store::CustomThemeStore;
use super::shell_store::{
    delete_hook_exclusion, list_hook_exclusions, load_shell_settings, save_shell_settings,
    toggle_hook_exclusion, upsert_hook_exclusion,
};

#[test]
fn shell_settings_default_opt_in_disabled_and_persists_clamped_bounds() {
    let temp = create_temp_test_dir("shell_store_settings");
    let _ = CustomThemeStore::open(temp.clone()).expect("open store");

    let initial = load_shell_settings(&temp).expect("load shell settings");
    assert!(!initial.glass_shell_enabled);
    assert!(!initial.window_chrome_hook_enabled);
    assert_eq!(initial.dock_position, DockPosition::Bottom);
    assert_eq!(initial.dock_icon_size, 48);

    let mut next = initial;
    next.glass_shell_enabled = true;
    next.window_chrome_hook_enabled = true;
    next.dock_position = DockPosition::Left;
    next.dock_icon_size = 120;
    next.glass_refraction_strength = 180;
    let saved = save_shell_settings(&temp, next).expect("save shell settings");
    assert_eq!(saved.dock_icon_size, 72);
    assert_eq!(saved.glass_refraction_strength, 100);

    let reloaded = load_shell_settings(&temp).expect("reload shell settings");
    assert!(reloaded.glass_shell_enabled);
    assert!(reloaded.window_chrome_hook_enabled);
    assert_eq!(reloaded.dock_position, DockPosition::Left);
    assert_eq!(reloaded.dock_icon_size, 72);

    remove_temp_test_dir(&temp);
}

#[test]
fn hook_exclusions_crud_validates_patterns_and_preserves_presets() {
    let temp = create_temp_test_dir("shell_store_exclusions");
    let _ = CustomThemeStore::open(temp.clone()).expect("open store");

    let seeded = list_hook_exclusions(&temp).expect("list seeded exclusions");
    assert!(seeded.iter().any(|r| r.id == "preset-browser-chrome" && r.is_preset && !r.enabled));
    assert!(seeded.iter().any(|r| {
        r.id == "preset-game-arenabreakout"
            && r.is_preset
            && r.enabled
            && r.pattern == "uagame.exe"
            && r.preset_group == "games"
    }));
    assert!(seeded.iter().any(|r| {
        r.id == "preset-game-ue-class"
            && r.is_preset
            && r.enabled
            && r.pattern == "unrealwindow"
            && r.preset_group == "games"
    }));

    let bad = upsert_hook_exclusion(
        &temp,
        HookExclusionUpsertInput {
            id: None,
            match_kind: MatchKind::ExactPath,
            pattern: "C:\\Games\\..\\evil.exe".to_string(),
            display_name: "Bad".to_string(),
            reason: String::new(),
            enabled: true,
        },
    );
    assert!(bad.is_err());

    let added = upsert_hook_exclusion(
        &temp,
        HookExclusionUpsertInput {
            id: None,
            match_kind: MatchKind::ProcessName,
            pattern: "Blender.EXE".to_string(),
            display_name: "Blender".to_string(),
            reason: "Keep Blender GPU viewport clean".to_string(),
            enabled: true,
        },
    )
    .expect("insert custom exclusion");
    assert_eq!(added.pattern, "blender.exe");
    assert!(!added.is_preset);

    let toggled_preset =
        toggle_hook_exclusion(&temp, "preset-browser-chrome", true).expect("toggle preset");
    assert!(toggled_preset.enabled);

    // Preset rows must not be deleted by delete_hook_exclusion.
    assert!(!delete_hook_exclusion(&temp, "preset-browser-chrome").expect("delete preset"));
    assert!(delete_hook_exclusion(&temp, &added.id).expect("delete custom rule"));

    remove_temp_test_dir(&temp);
}
