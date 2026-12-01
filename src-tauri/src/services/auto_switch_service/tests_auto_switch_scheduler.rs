use crate::domain::schedule_models::{AutoSwitchConfig, AutoSwitchMode, SolarScheduleComputation};
use crate::domain::theme_models::{LiveSystemAppearance, ThemeMode};

use super::auto_switch_scheduler::{evaluate_transition_decision, TransitionDecision};

fn sample_appearance(system_uses_light: bool, on_battery: bool, fullscreen: bool) -> LiveSystemAppearance {
    LiveSystemAppearance {
        system_uses_light,
        apps_use_light: system_uses_light,
        accent_color_hex: "#0078D4".to_string(),
        color_prevalence: false,
        enable_transparency: true,
        current_wallpaper: String::new(),
        current_theme_path: String::new(),
        taskbar_centered: false,
        on_battery,
        is_fullscreen_busy: fullscreen,
    }
}

fn sample_solar(target_phase: ThemeMode) -> SolarScheduleComputation {
    SolarScheduleComputation {
        sunrise_hhmm: "06:15".to_string(),
        sunset_hhmm: "17:30".to_string(),
        sunrise_minutes: 375,
        sunset_minutes: 1_050,
        target_phase,
        next_transition_hhmm: "17:30".to_string(),
        next_transition_in_minutes: 120,
    }
}

#[test]
fn defers_transition_while_fullscreen_game_guard_is_active() {
    let cfg = AutoSwitchConfig {
        enabled: true,
        mode: AutoSwitchMode::SunsetSunrise,
        pause_on_fullscreen: true,
        ..Default::default()
    };
    let live = sample_appearance(true, false, true);
    let solar = sample_solar(ThemeMode::Dark);

    assert_eq!(
        evaluate_transition_decision(&cfg, &solar, &live, 1_000, false),
        TransitionDecision::DeferredFullscreen
    );
    assert_eq!(
        evaluate_transition_decision(&cfg, &solar, &live, 1_000, true),
        TransitionDecision::SwitchTo(ThemeMode::Dark)
    );
}

#[test]
fn enforces_dark_mode_on_battery_when_configured() {
    let cfg = AutoSwitchConfig {
        enabled: true,
        mode: AutoSwitchMode::SunsetSunrise,
        dark_on_battery_saver: true,
        ..Default::default()
    };
    let live = sample_appearance(true, true, false);
    let solar = sample_solar(ThemeMode::Light);

    assert_eq!(
        evaluate_transition_decision(&cfg, &solar, &live, 1_000, false),
        TransitionDecision::SwitchTo(ThemeMode::Dark)
    );
}

#[test]
fn skips_transition_while_paused_or_already_matching() {
    let cfg = AutoSwitchConfig {
        enabled: true,
        mode: AutoSwitchMode::SunsetSunrise,
        paused_until_epoch_ms: 5_000,
        ..Default::default()
    };
    let live = sample_appearance(true, false, false);
    let solar = sample_solar(ThemeMode::Dark);

    assert_eq!(
        evaluate_transition_decision(&cfg, &solar, &live, 1_000, false),
        TransitionDecision::NoChange
    );

    let active_cfg = AutoSwitchConfig {
        enabled: true,
        mode: AutoSwitchMode::SunsetSunrise,
        paused_until_epoch_ms: 0,
        ..Default::default()
    };
    let matching_solar = sample_solar(ThemeMode::Light);
    assert_eq!(
        evaluate_transition_decision(&active_cfg, &matching_solar, &live, 1_000, false),
        TransitionDecision::NoChange
    );
}

#[test]
fn switches_when_system_matches_desired_but_app_polarity_differs() {
    let cfg = AutoSwitchConfig {
        enabled: true,
        mode: AutoSwitchMode::SunsetSunrise,
        ..Default::default()
    };
    let mut mixed_live = sample_appearance(false, false, false);
    mixed_live.apps_use_light = true;
    let dark_solar = sample_solar(ThemeMode::Dark);

    assert_eq!(
        evaluate_transition_decision(&cfg, &dark_solar, &mixed_live, 1_000, false),
        TransitionDecision::SwitchTo(ThemeMode::Dark)
    );
}

#[test]
fn forces_transition_when_wallpaper_is_out_of_sync_even_if_polarity_matches() {
    let cfg = AutoSwitchConfig {
        enabled: true,
        mode: AutoSwitchMode::SunsetSunrise,
        ..Default::default()
    };
    let dark_live = sample_appearance(false, false, false);
    let dark_solar = sample_solar(ThemeMode::Dark);

    assert_eq!(
        evaluate_transition_decision(&cfg, &dark_solar, &dark_live, 1_000, true),
        TransitionDecision::SwitchTo(ThemeMode::Dark)
    );
}
