use serde::{Deserialize, Serialize};

use crate::shm_contract::{read_utf16_fixed, ExclusionMatchCode, HookExclusionSlot};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchKind {
    ProcessName,
    ExactPath,
    FolderPrefix,
    WindowClass,
}

impl MatchKind {
    pub fn to_code(self) -> ExclusionMatchCode {
        match self {
            Self::ProcessName => ExclusionMatchCode::ProcessName,
            Self::ExactPath => ExclusionMatchCode::ExactPath,
            Self::FolderPrefix => ExclusionMatchCode::FolderPrefix,
            Self::WindowClass => ExclusionMatchCode::WindowClass,
        }
    }

    pub fn from_code(code: u32) -> Option<Self> {
        match ExclusionMatchCode::from_u32(code)? {
            ExclusionMatchCode::ProcessName => Some(Self::ProcessName),
            ExclusionMatchCode::ExactPath => Some(Self::ExactPath),
            ExclusionMatchCode::FolderPrefix => Some(Self::FolderPrefix),
            ExclusionMatchCode::WindowClass => Some(Self::WindowClass),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExclusionRuleSpec {
    pub match_kind: MatchKind,
    pub pattern: String,
    pub enabled: bool,
}

const CORE_SYSTEM_EXES: &[&str] = &[
    "explorer.exe",
    "csrss.exe",
    "dwm.exe",
    "lsass.exe",
    "winlogon.exe",
    "wininit.exe",
    "services.exe",
    "svchost.exe",
    "smss.exe",
    "fontdrvhost.exe",
    "sihost.exe",
    "taskhostw.exe",
    "searchhost.exe",
    "searchapp.exe",
    "shellexperiencehost.exe",
    "startmenuexperiencehost.exe",
    "textinputhost.exe",
    "applicationframehost.exe",
    "taskmgr.exe",
    "consent.exe",
    "lockapp.exe",
    "logonui.exe",
    "wintheme.exe",
    "wintheme-shell.exe",
];

const CORE_SYSTEM_CLASSES: &[&str] = &[
    "progman",
    "workerw",
    "shell_traywnd",
    "shell_secondarytraywnd",
    "windows.ui.core.corewindow",
    "xamlexplorerhostislandwindow",
    "multitaskingviewframe",
    "foregroundstaging",
    "notifyiconoverflowwindow",
    "winthemedockwindow",
    "winthememenubarwindow",
    "winthemetrayproxywindow",
];

const ANTICHEAT_AND_LAUNCHER_EXES: &[&str] = &[
    "easyanticheat.exe",
    "easyanticheat_eos.exe",
    "beservice.exe",
    "bedaisy.exe",
    "vgc.exe",
    "vgtray.exe",
    "riotclientservices.exe",
    "riotclientux.exe",
    "steam.exe",
    "steamwebhelper.exe",
    "epicgameslauncher.exe",
    "epicwebhelper.exe",
    "battle.net.exe",
    "eadesktop.exe",
    "ubisoftconnect.exe",
    "upc.exe",
    "uagame.exe",
    "arenabreakoutinfinite.exe",
    "abinfinite.exe",
    "ablauncher.exe",
    "abi_launcher.exe",
    "sguard64.exe",
    "sguardsvc64.exe",
    "ace-tray.exe",
    "ace-loader.exe",
    "tbs_browser.exe",
];

const GAME_ENGINE_CLASSES: &[&str] = &[
    "unrealwindow",
    "unitywndclass",
    "sdl_app",
    "cryengine",
    "glfw30",
    "godot_engine",
];

const GAME_DIR_MARKERS: &[&str] = &[
    "\\steamapps\\common\\",
    "\\epic games\\",
    "\\riot games\\",
    "\\battle.net\\",
    "\\ea games\\",
    "\\ubisoft game launcher\\games\\",
    "\\gog galaxy\\games\\",
    "\\xboxgames\\",
    "\\arena breakout infinite\\",
    "\\abinfinite\\",
];

const ANTICHEAT_MODULE_MARKERS: &[&str] = &[
    "easyanticheat",
    "battleye",
    "beclient",
    "beservice",
    "vanguard",
    "vgk",
    "vgc",
    "nprotect",
    "gameguard",
    "xigncode",
    "xhunter",
    "mhyprot",
    "faceit",
    "esportal",
    "sguard",
    "anticheatexpert",
    "ace-base",
    "ace-ats",
    "ace-csi",
    "ace-drv",
];

/// Validates and normalizes an exclusion pattern (rejects empty values, traversal `..`, and control characters).
pub fn normalize_and_validate_pattern(
    kind: MatchKind,
    raw: &str,
) -> Result<String, &'static str> {
    let trimmed = raw.trim().trim_matches('"');
    if trimmed.is_empty() {
        return Err("exclusion pattern must not be empty");
    }
    if trimmed.len() >= 256 {
        return Err("exclusion pattern exceeds 255 characters");
    }
    if trimmed.chars().any(|ch| ch.is_control()) {
        return Err("exclusion pattern contains control characters");
    }
    if trimmed == "*" || trimmed == "*.*" {
        return Err("blanket wildcard exclusions are not allowed");
    }

    let normalized = trimmed.replace('/', "\\").to_ascii_lowercase();
    if normalized
        .split('\\')
        .any(|seg| seg == ".." || seg.contains(".."))
    {
        return Err("parent traversal '..' is not allowed in exclusion pattern");
    }

    match kind {
        MatchKind::ProcessName => {
            if normalized.contains('\\') || normalized.contains(':') {
                return Err("process_name must be an executable filename without path separators");
            }
            if !normalized.ends_with(".exe") {
                return Err("process_name must end with .exe");
            }
            Ok(normalized)
        }
        MatchKind::ExactPath | MatchKind::FolderPrefix => {
            if !normalized.contains('\\') && !normalized.contains(':') {
                return Err("path exclusion must include directory or drive separator");
            }
            Ok(normalized.trim_end_matches('\\').to_string())
        }
        MatchKind::WindowClass => {
            if normalized.contains('\\') {
                return Err("window_class must not contain path separators");
            }
            Ok(normalized)
        }
    }
}

/// Checks Tier-1 immutable safety exclusions (Windows shell/core, games, anti-cheat, launchers).
pub fn is_builtin_protected_target(
    exe_name: &str,
    exe_path: &str,
    window_class: &str,
    loaded_modules: &[String],
) -> bool {
    let exe_l = exe_name.trim().to_ascii_lowercase();
    let path_l = exe_path.trim().replace('/', "\\").to_ascii_lowercase();
    let class_l = window_class.trim().to_ascii_lowercase();

    if CORE_SYSTEM_EXES.contains(&exe_l.as_str()) {
        return true;
    }
    if CORE_SYSTEM_CLASSES.contains(&class_l.as_str()) {
        return true;
    }
    if ANTICHEAT_AND_LAUNCHER_EXES.contains(&exe_l.as_str()) {
        return true;
    }
    if GAME_ENGINE_CLASSES.iter().any(|c| class_l == *c || class_l.starts_with(c)) {
        return true;
    }
    if GAME_DIR_MARKERS.iter().any(|marker| path_l.contains(marker)) {
        return true;
    }
    if loaded_modules.iter().any(|m| {
        let lower = m.to_ascii_lowercase();
        ANTICHEAT_MODULE_MARKERS.iter().any(|tag| lower.contains(tag))
    }) {
        return true;
    }
    false
}

/// Checks Tier-2/3 user and preset exclusion rules against a target window/process.
pub fn matches_user_exclusion_rules(
    rules: &[ExclusionRuleSpec],
    exe_name: &str,
    exe_path: &str,
    window_class: &str,
) -> bool {
    let exe_l = exe_name.trim().to_ascii_lowercase();
    let path_l = exe_path
        .trim()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase();
    let class_l = window_class.trim().to_ascii_lowercase();

    rules.iter().filter(|r| r.enabled).any(|rule| {
        let pat = rule.pattern.trim().to_ascii_lowercase();
        if pat.is_empty() {
            return false;
        }
        match rule.match_kind {
            MatchKind::ProcessName => !exe_l.is_empty() && exe_l == pat,
            MatchKind::ExactPath => !path_l.is_empty() && path_l == pat,
            MatchKind::FolderPrefix => {
                !path_l.is_empty()
                    && (path_l == pat
                        || path_l
                            .strip_prefix(&pat)
                            .is_some_and(|rest| rest.starts_with('\\')))
            }
            MatchKind::WindowClass => !class_l.is_empty() && class_l == pat,
        }
    })
}

/// Decodes enabled exclusion rules cleanly from shared-memory `HookExclusionSlot` array.
pub fn decode_slots(slots: &[HookExclusionSlot], count: u32) -> Vec<ExclusionRuleSpec> {
    let capped = (count as usize).min(slots.len());
    let mut out = Vec::with_capacity(capped);
    for slot in &slots[..capped] {
        let Some(kind) = MatchKind::from_code(slot.match_kind) else {
            continue;
        };
        let pattern = read_utf16_fixed(&slot.pattern);
        if pattern.is_empty() {
            continue;
        }
        out.push(ExclusionRuleSpec {
            match_kind: kind,
            pattern,
            enabled: slot.enabled != 0,
        });
    }
    out
}
