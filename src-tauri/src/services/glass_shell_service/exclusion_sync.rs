use std::path::Path;

use wintheme_ipc::shm_contract::{write_utf16_fixed, HookExclusionSlot, MAX_EXCLUSION_SLOTS};

use crate::domain::shell_models::HookExclusionRule;

const EXCLUDED_TXT_NAME: &str = "excluded_windows.txt";

/// Packs enabled hook exclusions cleanly into fixed cross-arch `HookExclusionSlot` entries.
pub fn pack_exclusion_slots(
    rules: &[HookExclusionRule],
) -> ([HookExclusionSlot; MAX_EXCLUSION_SLOTS], u32) {
    let mut slots = [HookExclusionSlot::default(); MAX_EXCLUSION_SLOTS];
    let mut count = 0usize;
    for rule in rules {
        if !rule.enabled || count >= MAX_EXCLUSION_SLOTS {
            continue;
        }
        let pattern = rule.pattern.trim();
        if pattern.is_empty() {
            continue;
        }
        slots[count].match_kind = rule.match_kind.to_code() as u32;
        slots[count].enabled = 1;
        write_utf16_fixed(&mut slots[count].pattern, pattern);
        count += 1;
    }
    (slots, count as u32)
}

/// Atomically mirrors enabled exclusions to `%LOCALAPPDATA%\WinTheme\excluded_windows.txt`.
pub fn write_excluded_windows_txt(root_dir: &Path, rules: &[HookExclusionRule]) {
    let mut lines = vec![
        "# WinTheme Active Hook Exclusions (auto-synced from SQLite hook_exclusions)".to_string(),
        "# Format: <match_kind>|<pattern>".to_string(),
    ];
    for rule in rules.iter().filter(|r| r.enabled) {
        let kind = match rule.match_kind {
            wintheme_ipc::exclusion_rules::MatchKind::ProcessName => "process_name",
            wintheme_ipc::exclusion_rules::MatchKind::ExactPath => "exact_path",
            wintheme_ipc::exclusion_rules::MatchKind::FolderPrefix => "folder_prefix",
            wintheme_ipc::exclusion_rules::MatchKind::WindowClass => "window_class",
        };
        lines.push(format!("{kind}|{}", rule.pattern.trim()));
    }
    let body = format!("{}\r\n", lines.join("\r\n"));
    let target = root_dir.join(EXCLUDED_TXT_NAME);
    let tmp = root_dir.join(format!("{EXCLUDED_TXT_NAME}.tmp"));
    if std::fs::write(&tmp, body.as_bytes()).is_ok() {
        let _ = std::fs::rename(&tmp, &target);
    }
}
