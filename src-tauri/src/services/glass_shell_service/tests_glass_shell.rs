use wintheme_ipc::exclusion_rules::MatchKind;
use wintheme_ipc::shm_contract::read_utf16_fixed;

use crate::domain::shell_models::{HookExclusionRule, RunningAppProtection};
use crate::test_support::{create_temp_test_dir, remove_temp_test_dir};

use super::exclusion_sync::{pack_exclusion_slots, write_excluded_windows_txt};
use super::running_apps::classify_candidate_protection;

fn make_rule(id: &str, kind: MatchKind, pattern: &str, enabled: bool) -> HookExclusionRule {
    HookExclusionRule {
        id: id.to_string(),
        match_kind: kind,
        pattern: pattern.to_string(),
        display_name: pattern.to_string(),
        reason: String::new(),
        enabled,
        is_preset: false,
        preset_group: "custom".to_string(),
        created_at: String::new(),
        updated_at: String::new(),
    }
}

#[test]
fn packs_only_enabled_rules_and_writes_excluded_windows_txt() {
    let temp = create_temp_test_dir("glass_shell_exclusion_sync");
    let rules = vec![
        make_rule("r1", MatchKind::ProcessName, "chrome.exe", true),
        make_rule("r2", MatchKind::ProcessName, "notepad.exe", false),
        make_rule("r3", MatchKind::FolderPrefix, "d:\\apps\\studio", true),
    ];

    let (slots, count) = pack_exclusion_slots(&rules);
    assert_eq!(count, 2);
    assert_eq!(read_utf16_fixed(&slots[0].pattern), "chrome.exe");
    assert_eq!(read_utf16_fixed(&slots[1].pattern), "d:\\apps\\studio");

    write_excluded_windows_txt(&temp, &rules);
    let txt = std::fs::read_to_string(temp.join("excluded_windows.txt")).expect("read mirror file");
    assert!(txt.contains("process_name|chrome.exe"));
    assert!(txt.contains("folder_prefix|d:\\apps\\studio"));
    assert!(!txt.contains("notepad.exe"));

    remove_temp_test_dir(&temp);
}

#[test]
fn classifies_running_candidates_across_all_three_protection_tiers() {
    let rules = vec![make_rule("r-blender", MatchKind::ProcessName, "blender.exe", true)];

    assert_eq!(
        classify_candidate_protection(
            &rules,
            "explorer.exe",
            "C:\\Windows\\explorer.exe",
            "CabinetWClass",
            &[],
            false
        )
        .0,
        RunningAppProtection::ProtectedCoreOrGame
    );

    assert_eq!(
        classify_candidate_protection(
            &rules,
            "regedit.exe",
            "C:\\Windows\\regedit.exe",
            "RegEdit_RegEdit",
            &[],
            true
        )
        .0,
        RunningAppProtection::ProtectedAdmin
    );

    let (prot, rule_id) = classify_candidate_protection(
        &rules,
        "blender.exe",
        "C:\\Program Files\\Blender\\blender.exe",
        "GHOST_WindowClass",
        &[],
        false,
    );
    assert_eq!(prot, RunningAppProtection::ExcludedByUser);
    assert_eq!(rule_id.as_deref(), Some("r-blender"));

    assert_eq!(
        classify_candidate_protection(
            &rules,
            "notepad.exe",
            "C:\\Windows\\System32\\notepad.exe",
            "Notepad",
            &[],
            false
        )
        .0,
        RunningAppProtection::Eligible
    );
}

#[test]
fn stages_native_binaries_into_runtime_dir_and_stays_idempotent() {
    let temp = create_temp_test_dir("glass_shell_runtime_stage");
    let src_dir = temp.join("src");
    std::fs::create_dir_all(&src_dir).expect("create src");

    let names = [
        "wintheme-shell.exe",
        "wintheme-hook-host32.exe",
        "WinThemeHookStub64.dll",
        "WinThemeHookStub32.dll",
        "WinThemeChrome64.dll",
        "WinThemeChrome32.dll",
    ];
    for n in names {
        std::fs::write(src_dir.join(n), format!("stub-{n}")).expect("write src");
    }

    let raw = super::ResolvedNativeAssets {
        shell_exe: Some(src_dir.join("wintheme-shell.exe")),
        hook_stub_64: Some(src_dir.join("WinThemeHookStub64.dll")),
        hook_stub_32: Some(src_dir.join("WinThemeHookStub32.dll")),
        chrome_payload_64: Some(src_dir.join("WinThemeChrome64.dll")),
        chrome_payload_32: Some(src_dir.join("WinThemeChrome32.dll")),
    };

    let staged = super::stage_runtime_native_assets(&temp, &raw);
    let runtime_dir = temp.join("native-runtime");
    assert_eq!(staged.shell_exe.as_deref(), Some(runtime_dir.join("wintheme-shell.exe").as_path()));
    assert!(runtime_dir.join("wintheme-hook-host32.exe").is_file());
    assert!(staged.chrome_payload_64.as_deref().is_some_and(|p| p.is_file()));

    let second = super::stage_runtime_native_assets(&temp, &raw);
    assert_eq!(second.shell_exe, staged.shell_exe);

    remove_temp_test_dir(&temp);
}
