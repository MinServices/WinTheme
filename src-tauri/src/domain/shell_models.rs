use serde::{Deserialize, Serialize};
use wintheme_ipc::exclusion_rules::MatchKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DockPosition {
    Bottom,
    Left,
    Right,
}

impl Default for DockPosition {
    fn default() -> Self {
        Self::Bottom
    }
}

/// Deep Liquid Glass Shell & Window Chrome hook configuration (opt-in disabled by default).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellSettings {
    pub glass_shell_enabled: bool,
    pub window_chrome_hook_enabled: bool,
    pub top_menubar_enabled: bool,
    pub dock_position: DockPosition,
    pub dock_icon_size: u8,
    pub dock_magnification: bool,
    pub dock_auto_hide: bool,
    pub dock_smart_hide: bool,
    pub glass_refraction_strength: u8,
    pub chrome_rounded_corners: bool,
    pub dialog_theming_enabled: bool,
    pub game_mode_auto_pause: bool,
    pub updated_at: String,
}

impl Default for ShellSettings {
    fn default() -> Self {
        Self {
            glass_shell_enabled: false,
            window_chrome_hook_enabled: false,
            top_menubar_enabled: true,
            dock_position: DockPosition::Bottom,
            dock_icon_size: 48,
            dock_magnification: false,
            dock_auto_hide: false,
            dock_smart_hide: true,
            glass_refraction_strength: 60,
            chrome_rounded_corners: true,
            dialog_theming_enabled: true,
            game_mode_auto_pause: true,
            updated_at: super::iso8601_now(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExclusionPresetGroup {
    Custom,
    Browsers,
    Creative,
    Security,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HookExclusionRule {
    pub id: String,
    pub match_kind: MatchKind,
    pub pattern: String,
    pub display_name: String,
    pub reason: String,
    pub enabled: bool,
    pub is_preset: bool,
    pub preset_group: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HookExclusionUpsertInput {
    pub id: Option<String>,
    pub match_kind: MatchKind,
    pub pattern: String,
    pub display_name: String,
    pub reason: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunningAppProtection {
    Eligible,
    ExcludedByUser,
    ProtectedCoreOrGame,
    ProtectedAdmin,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunningAppCandidate {
    pub pid: u32,
    pub exe_name: String,
    pub exe_path: String,
    pub window_class: String,
    pub window_title: String,
    pub protection: RunningAppProtection,
    pub matched_rule_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellRuntimeStatus {
    pub shell_running: bool,
    pub watchdog_running: bool,
    pub shell_binary_ready: bool,
    pub hook_dlls_ready: bool,
    pub active_hooks_count: u32,
    pub exclusion_rules_active: u32,
    pub hotkey_hint: String,
}
