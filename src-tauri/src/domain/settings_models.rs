use serde::{Deserialize, Serialize};

use super::schedule_models::{AutoSwitchConfig, SolarScheduleComputation};
use super::theme_models::{
    AppearanceSnapshot, CustomThemeRecord, LiveSystemAppearance, ThemeMode, WindowsBuiltinTheme,
};

pub const DEFAULT_GITHUB_RELEASE_URL: &str =
    "https://api.github.com/repos/MinServices/WinTheme/releases/latest";

fn default_app_theme_mode() -> ThemeMode {
    ThemeMode::Dark
}

fn default_auto_check_updates() -> bool {
    true
}

fn default_update_feed_url() -> String {
    DEFAULT_GITHUB_RELEASE_URL.to_string()
}

/// UI accent palette options for the WinTheme window itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UiPaletteId {
    Default,
    Ocean,
    Emerald,
    Amber,
    Violet,
}

/// Supported interface languages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum SupportedLanguage {
    En,
    Vi,
}

/// Persisted startup, system tray, and UI preferences.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AppSettings {
    pub schema_version: u32,
    pub start_with_windows: bool,
    pub start_minimized_to_tray: bool,
    pub close_to_tray: bool,
    pub language: SupportedLanguage,
    pub ui_palette: UiPaletteId,
    #[serde(default = "default_app_theme_mode")]
    pub app_theme_mode: ThemeMode,
    #[serde(default = "default_auto_check_updates")]
    pub auto_check_updates: bool,
    #[serde(default = "default_update_feed_url")]
    pub update_feed_url: String,
    pub updated_at: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            schema_version: 1,
            start_with_windows: false,
            start_minimized_to_tray: true,
            close_to_tray: true,
            language: SupportedLanguage::Vi,
            ui_palette: UiPaletteId::Default,
            app_theme_mode: ThemeMode::Dark,
            auto_check_updates: true,
            update_feed_url: DEFAULT_GITHUB_RELEASE_URL.to_string(),
            updated_at: super::iso8601_now(),
        }
    }
}

/// Release check result returned by the GitHub / S3 updater service.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: String,
    pub release_name: String,
    pub release_notes: String,
    pub published_at: String,
    pub download_url: String,
    pub asset_file_name: String,
    pub installer_kind: String,
    pub has_update: bool,
    pub is_manual_check: bool,
    pub feed_url: String,
    pub checked_at: String,
    pub status_message: String,
}

/// Consolidated state snapshot returned to the frontend across IPC and real-time events.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppFullSnapshot {
    pub app_version: String,
    pub is_windows: bool,
    pub system_themes: Vec<WindowsBuiltinTheme>,
    pub custom_themes: Vec<CustomThemeRecord>,
    pub current_appearance: LiveSystemAppearance,
    pub last_snapshot: Option<AppearanceSnapshot>,
    pub schedule_config: AutoSwitchConfig,
    pub solar_computation: SolarScheduleComputation,
    pub app_settings: AppSettings,
    pub cursor_schemes: Vec<String>,
    pub sound_schemes: Vec<String>,
    pub last_auto_event_message: String,
}
