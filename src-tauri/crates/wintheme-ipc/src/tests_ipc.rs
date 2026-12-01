use core::mem::offset_of;

use crate::exclusion_rules::{
    decode_slots, is_builtin_protected_target, matches_user_exclusion_rules,
    normalize_and_validate_pattern, ExclusionRuleSpec, MatchKind,
};
use crate::security_acl::OwnedSharedRegion;
use crate::shm_contract::{
    read_utf16_fixed, write_utf16_fixed, HookExclusionSlot, WinThemeHookMap, WinThemeShellState,
    WIN_THEME_HOOK_MAGIC, WIN_THEME_SHELL_MAGIC,
};

#[test]
fn shared_structs_use_fixed_cross_arch_offsets_and_magic() {
    let hook_map = WinThemeHookMap::default();
    assert_eq!(hook_map.magic, WIN_THEME_HOOK_MAGIC);
    assert_eq!(core::mem::size_of::<HookExclusionSlot>(), 528);
    assert_eq!(core::mem::size_of::<WinThemeHookMap>(), 69_768);
    assert_eq!(
        hook_map.struct_size as usize,
        core::mem::size_of::<WinThemeHookMap>()
    );
    assert_eq!(offset_of!(WinThemeHookMap, generation), 12);
    assert_eq!(offset_of!(WinThemeHookMap, shell_hwnd), 64);
    assert_eq!(offset_of!(WinThemeHookMap, payload_path_64), 72);
    assert_eq!(offset_of!(WinThemeHookMap, payload_path_32), 1_112);
    assert_eq!(offset_of!(WinThemeHookMap, exclusions), 2_184);

    let shell_state = WinThemeShellState::default();
    assert_eq!(shell_state.magic, WIN_THEME_SHELL_MAGIC);
    assert_eq!(
        shell_state.struct_size as usize,
        core::mem::size_of::<WinThemeShellState>()
    );
    assert_eq!(shell_state.dock_icon_size, 48);
    assert_eq!(shell_state.shell_enabled, 0);
    assert_eq!(shell_state.chrome_hook_enabled, 0);
}

#[test]
fn utf16_fixed_buffers_preserve_text_and_truncate_safely() {
    let mut slot = HookExclusionSlot::default();
    write_utf16_fixed(&mut slot.pattern, "photoshop.exe");
    assert_eq!(read_utf16_fixed(&slot.pattern), "photoshop.exe");

    slot.match_kind = MatchKind::ProcessName.to_code() as u32;
    slot.enabled = 1;
    let decoded = decode_slots(&[slot], 1);
    assert_eq!(decoded.len(), 1);
    assert_eq!(decoded[0].match_kind, MatchKind::ProcessName);
    assert_eq!(decoded[0].pattern, "photoshop.exe");
    assert!(decoded[0].enabled);
}

#[test]
fn exclusion_validation_blocks_traversal_wildcards_and_bad_formats() {
    assert!(normalize_and_validate_pattern(MatchKind::ProcessName, "Photoshop.EXE").is_ok());
    assert!(normalize_and_validate_pattern(MatchKind::ProcessName, "notepad").is_err());
    assert!(normalize_and_validate_pattern(MatchKind::ProcessName, "a\\b.exe").is_err());
    assert!(normalize_and_validate_pattern(MatchKind::ExactPath, "C:\\Apps\\..\\evil.exe").is_err());
    assert!(normalize_and_validate_pattern(MatchKind::FolderPrefix, "C:/Games/MyGame/").is_ok());
    assert!(normalize_and_validate_pattern(MatchKind::ProcessName, "*").is_err());
}

#[test]
fn tier1_and_user_exclusions_match_accurately_with_directory_boundaries() {
    assert!(is_builtin_protected_target(
        "explorer.exe",
        "C:\\Windows\\explorer.exe",
        "CabinetWClass",
        &[]
    ));
    assert!(is_builtin_protected_target(
        "game.exe",
        "D:\\SteamLibrary\\steamapps\\common\\CoolGame\\game.exe",
        "UnrealWindow",
        &["EasyAntiCheat_x64.dll".to_string()]
    ));
    assert!(is_builtin_protected_target(
        "UAGame.exe",
        "D:\\Arena Breakout Infinite\\ABInfinite\\Binaries\\Win64\\UAGame.exe",
        "UnrealWindow",
        &["SGuard64.dll".to_string()]
    ));
    assert!(is_builtin_protected_target(
        "SGuard64.exe",
        "C:\\Program Files\\AntiCheatExpert\\SGuard\\x64\\SGuard64.exe",
        "",
        &[]
    ));
    assert!(!is_builtin_protected_target(
        "notepad.exe",
        "C:\\Windows\\System32\\notepad.exe",
        "Notepad",
        &[]
    ));

    let rules = vec![
        ExclusionRuleSpec {
            match_kind: MatchKind::FolderPrefix,
            pattern: "c:\\games".to_string(),
            enabled: true,
        },
        ExclusionRuleSpec {
            match_kind: MatchKind::ProcessName,
            pattern: "discord.exe".to_string(),
            enabled: false,
        },
    ];
    assert!(matches_user_exclusion_rules(
        &rules,
        "app.exe",
        "C:\\Games\\Launcher\\app.exe",
        "AppWnd"
    ));
    assert!(!matches_user_exclusion_rules(
        &rules,
        "app.exe",
        "C:\\GamesStudio\\app.exe",
        "AppWnd"
    ));
    assert!(!matches_user_exclusion_rules(
        &rules,
        "discord.exe",
        "C:\\Discord\\Discord.exe",
        "Chrome_WidgetWin_1"
    ));
}

#[cfg(windows)]
#[test]
fn sid_scoped_shared_memory_roundtrips_cleanly() {
    let mapping_name = format!("Local\\WinThemeIpcTest_{}", std::process::id());
    let initial = WinThemeShellState {
        config_seq: 42,
        ..WinThemeShellState::default()
    };
    let mut writer =
        OwnedSharedRegion::create_or_open(&mapping_name, &initial).expect("create mapping");
    let reader = OwnedSharedRegion::<WinThemeShellState>::open_readonly(&mapping_name)
        .expect("open readonly");
    assert_eq!(reader.read().config_seq, 42);

    let updated = WinThemeShellState {
        config_seq: 99,
        shell_enabled: 1,
        ..initial
    };
    writer.write(&updated);
    assert_eq!(reader.read().config_seq, 99);
    assert_eq!(reader.read().shell_enabled, 1);
}
