use crate::domain::schedule_models::{AutoSwitchConfig, AutoSwitchMode};
use crate::domain::theme_models::ThemeMode;

use super::solar_calculator::{
    compute_noaa_sunrise_sunset_minutes, compute_solar_schedule, evaluate_phase_and_countdown,
    format_minutes_hhmm, parse_hhmm_to_minutes, LocalClockSnapshot,
};

#[test]
fn computes_reasonable_sunrise_sunset_for_hanoi() {
    // Ha Noi (21.0285 N, 105.8542 E, UTC+7 = +420m) in late November
    let (sunrise, sunset) =
        compute_noaa_sunrise_sunset_minutes(2026, 11, 29, 21.0285, 105.8542, 420);

    // Expect sunrise around 06:00-06:35 and sunset around 17:05-17:45
    assert!((350..=405).contains(&sunrise), "sunrise={sunrise}");
    assert!((1_020..=1_075).contains(&sunset), "sunset={sunset}");
}

#[test]
fn handles_day_night_wrap_around_midnight_correctly() {
    // Day 06:30 (390), Night 18:30 (1110)
    assert_eq!(
        evaluate_phase_and_countdown(400, 390, 1_110),
        (ThemeMode::Light, 1_110, 710)
    );
    assert_eq!(
        evaluate_phase_and_countdown(1_200, 390, 1_110),
        (ThemeMode::Dark, 390, 630)
    );
    assert_eq!(
        evaluate_phase_and_countdown(120, 390, 1_110),
        (ThemeMode::Dark, 390, 270)
    );

    // Inverted custom schedule (e.g. Light starts at 20:00, Dark starts at 06:00)
    assert_eq!(
        evaluate_phase_and_countdown(1_320, 1_200, 360),
        (ThemeMode::Light, 360, 480)
    );
    assert_eq!(
        evaluate_phase_and_countdown(600, 1_200, 360),
        (ThemeMode::Dark, 1_200, 600)
    );
}

#[test]
fn applies_custom_schedule_and_offsets_to_solar_computation() {
    let mut cfg = AutoSwitchConfig {
        enabled: true,
        mode: AutoSwitchMode::CustomTime,
        light_time_hhmm: "07:15".to_string(),
        dark_time_hhmm: "19:45".to_string(),
        ..Default::default()
    };
    let clock = LocalClockSnapshot {
        year: 2026,
        month: 11,
        day: 29,
        minutes_since_midnight: 480, // 08:00
        utc_offset_minutes: 420,
    };

    let custom_res = compute_solar_schedule(&cfg, clock);
    assert_eq!(custom_res.sunrise_hhmm, "07:15");
    assert_eq!(custom_res.sunset_hhmm, "19:45");
    assert_eq!(custom_res.target_phase, ThemeMode::Light);
    assert_eq!(custom_res.next_transition_hhmm, "19:45");

    cfg.mode = AutoSwitchMode::SunsetSunrise;
    cfg.sunrise_offset_min = -15;
    cfg.sunset_offset_min = 20;
    let solar_res = compute_solar_schedule(&cfg, clock);
    assert_eq!(solar_res.target_phase, ThemeMode::Light);
    assert_eq!(parse_hhmm_to_minutes(&solar_res.sunrise_hhmm).is_some(), true);
    assert_eq!(format_minutes_hhmm(0), "00:00");
    assert_eq!(format_minutes_hhmm(1_439), "23:59");
}
