use serde::{Deserialize, Serialize};

use super::theme_models::ThemeMode;

/// Scheduling mode for iOS-style automatic light/dark switching.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutoSwitchMode {
    Off,
    SunsetSunrise,
    CustomTime,
}

/// Persisted auto-switch policy and context-guard rules.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AutoSwitchConfig {
    pub enabled: bool,
    pub mode: AutoSwitchMode,
    pub latitude: f64,
    pub longitude: f64,
    pub location_label: String,
    pub sunrise_offset_min: i32,
    pub sunset_offset_min: i32,
    pub light_time_hhmm: String,
    pub dark_time_hhmm: String,
    pub preferred_light_theme_id: String,
    pub preferred_dark_theme_id: String,
    pub pause_on_fullscreen: bool,
    pub dark_on_battery_saver: bool,
    pub paused_until_epoch_ms: i64,
    pub updated_at: String,
}

impl Default for AutoSwitchConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: AutoSwitchMode::SunsetSunrise,
            latitude: 21.0285,
            longitude: 105.8542,
            location_label: "Ha Noi, VN".to_string(),
            sunrise_offset_min: 0,
            sunset_offset_min: 0,
            light_time_hhmm: "06:30".to_string(),
            dark_time_hhmm: "18:30".to_string(),
            preferred_light_theme_id: String::new(),
            preferred_dark_theme_id: String::new(),
            pause_on_fullscreen: true,
            dark_on_battery_saver: false,
            paused_until_epoch_ms: 0,
            updated_at: super::iso8601_now(),
        }
    }
}

/// Real-time computed sunrise/sunset schedule and countdown to next switch.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SolarScheduleComputation {
    pub sunrise_hhmm: String,
    pub sunset_hhmm: String,
    pub sunrise_minutes: i32,
    pub sunset_minutes: i32,
    pub target_phase: ThemeMode,
    pub next_transition_hhmm: String,
    pub next_transition_in_minutes: i32,
}
