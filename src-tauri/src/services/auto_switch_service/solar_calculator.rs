use crate::domain::schedule_models::{AutoSwitchConfig, AutoSwitchMode, SolarScheduleComputation};
use crate::domain::theme_models::ThemeMode;

/// Local calendar date, clock minutes since midnight, and UTC offset in minutes.
#[derive(Debug, Clone, Copy)]
pub struct LocalClockSnapshot {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub minutes_since_midnight: i32,
    pub utc_offset_minutes: i32,
}

/// Reads current Windows local time and exact UTC offset (including DST).
pub fn current_local_clock() -> LocalClockSnapshot {
    #[cfg(windows)]
    {
        read_windows_local_clock()
    }
    #[cfg(not(windows))]
    {
        LocalClockSnapshot {
            year: 2026,
            month: 11,
            day: 29,
            minutes_since_midnight: 720,
            utc_offset_minutes: 0,
        }
    }
}

#[cfg(windows)]
fn read_windows_local_clock() -> LocalClockSnapshot {
    use windows::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};

    let local = unsafe { GetLocalTime() };
    let utc = unsafe { GetSystemTime() };

    let local_mins = (local.wHour as i32) * 60 + (local.wMinute as i32);
    let utc_mins = (utc.wHour as i32) * 60 + (utc.wMinute as i32);

    let local_days = civil_days(local.wYear as i32, local.wMonth as u32, local.wDay as u32);
    let utc_days = civil_days(utc.wYear as i32, utc.wMonth as u32, utc.wDay as u32);
    let offset = (local_days - utc_days) * 1_440 + (local_mins - utc_mins);

    LocalClockSnapshot {
        year: local.wYear as i32,
        month: local.wMonth as u32,
        day: local.wDay as u32,
        minutes_since_midnight: local_mins,
        utc_offset_minutes: offset,
    }
}

/// Computes astronomical sunrise & sunset (NOAA formula) in local minutes since midnight `[0, 1439]`.
pub fn compute_noaa_sunrise_sunset_minutes(
    year: i32,
    month: u32,
    day: u32,
    latitude: f64,
    longitude: f64,
    utc_offset_minutes: i32,
) -> (i32, i32) {
    let doy = day_of_year(year, month, day) as f64;
    let total_days = if is_leap_year(year) { 366.0 } else { 365.0 };

    let gamma = (2.0 * std::f64::consts::PI / total_days) * (doy - 1.0);
    let eq_time = 229.18
        * (0.000075
            + 0.001868 * gamma.cos()
            - 0.032077 * gamma.sin()
            - 0.014615 * (2.0 * gamma).cos()
            - 0.040849 * (2.0 * gamma).sin());

    let decl = 0.006918
        - 0.399912 * gamma.cos()
        + 0.070257 * gamma.sin()
        - 0.006758 * (2.0 * gamma).cos()
        + 0.000907 * (2.0 * gamma).sin()
        - 0.002697 * (3.0 * gamma).cos()
        + 0.00148 * (3.0 * gamma).sin();

    let lat_rad = latitude.clamp(-89.9, 89.9).to_radians();
    let zenith_rad = 90.833_f64.to_radians();
    let cos_ha = (zenith_rad.cos() / (lat_rad.cos() * decl.cos())) - (lat_rad.tan() * decl.tan());

    if cos_ha >= 1.0 {
        // Polar night fallback
        return (420, 420);
    }
    if cos_ha <= -1.0 {
        // Midnight sun fallback
        return (0, 1_439);
    }

    let ha_deg = cos_ha.acos().to_degrees();
    let sunrise_utc = 720.0 - 4.0 * (longitude + ha_deg) - eq_time;
    let sunset_utc = 720.0 - 4.0 * (longitude - ha_deg) - eq_time;

    let sunrise_local = (sunrise_utc + utc_offset_minutes as f64)
        .round()
        .rem_euclid(1_440.0) as i32;
    let sunset_local = (sunset_utc + utc_offset_minutes as f64)
        .round()
        .rem_euclid(1_440.0) as i32;

    (sunrise_local, sunset_local)
}

/// Evaluates schedule configuration against `clock` to determine current target phase and countdown.
pub fn compute_solar_schedule(
    config: &AutoSwitchConfig,
    clock: LocalClockSnapshot,
) -> SolarScheduleComputation {
    let (raw_sunrise, raw_sunset) = compute_noaa_sunrise_sunset_minutes(
        clock.year,
        clock.month,
        clock.day,
        config.latitude,
        config.longitude,
        clock.utc_offset_minutes,
    );

    let (light_min, dark_min) = match config.mode {
        AutoSwitchMode::CustomTime => (
            parse_hhmm_to_minutes(&config.light_time_hhmm).unwrap_or(390),
            parse_hhmm_to_minutes(&config.dark_time_hhmm).unwrap_or(1_110),
        ),
        AutoSwitchMode::SunsetSunrise | AutoSwitchMode::Off => (
            (raw_sunrise + config.sunrise_offset_min).rem_euclid(1_440),
            (raw_sunset + config.sunset_offset_min).rem_euclid(1_440),
        ),
    };

    let (target_phase, next_min, countdown) =
        evaluate_phase_and_countdown(clock.minutes_since_midnight, light_min, dark_min);

    SolarScheduleComputation {
        sunrise_hhmm: format_minutes_hhmm(light_min),
        sunset_hhmm: format_minutes_hhmm(dark_min),
        sunrise_minutes: light_min,
        sunset_minutes: dark_min,
        target_phase,
        next_transition_hhmm: format_minutes_hhmm(next_min),
        next_transition_in_minutes: countdown,
    }
}

/// Evaluates whether `now_minutes` falls in Day (`Light`) or Night (`Dark`) and minutes until next switch.
pub fn evaluate_phase_and_countdown(
    now_minutes: i32,
    light_minutes: i32,
    dark_minutes: i32,
) -> (ThemeMode, i32, i32) {
    let now = now_minutes.rem_euclid(1_440);
    let light = light_minutes.rem_euclid(1_440);
    let dark = dark_minutes.rem_euclid(1_440);

    if light == dark {
        return (ThemeMode::Dark, light, 1_440);
    }

    let is_light = if light < dark {
        now >= light && now < dark
    } else {
        now >= light || now < dark
    };

    if is_light {
        let diff = (dark - now).rem_euclid(1_440);
        (ThemeMode::Light, dark, if diff == 0 { 1_440 } else { diff })
    } else {
        let diff = (light - now).rem_euclid(1_440);
        (ThemeMode::Dark, light, if diff == 0 { 1_440 } else { diff })
    }
}

/// Parses `"HH:mm"` into minutes since midnight `[0, 1439]`.
pub fn parse_hhmm_to_minutes(hhmm: &str) -> Option<i32> {
    let (h_str, m_str) = hhmm.trim().split_once(':')?;
    let h: i32 = h_str.parse().ok()?;
    let m: i32 = m_str.parse().ok()?;
    if !(0..=23).contains(&h) || !(0..=59).contains(&m) {
        return None;
    }
    Some(h * 60 + m)
}

/// Formats minutes since midnight `[0, 1439]` into `"HH:mm"`.
pub fn format_minutes_hhmm(minutes: i32) -> String {
    let norm = minutes.rem_euclid(1_440);
    let h = norm / 60;
    let m = norm % 60;
    format!("{h:02}:{m:02}")
}

fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

fn day_of_year(year: i32, month: u32, day: u32) -> u32 {
    let month_days = [
        31u32,
        if is_leap_year(year) { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    let idx = month.saturating_sub(1).min(11) as usize;
    let sum_prev: u32 = month_days.iter().take(idx).sum();
    sum_prev + day.clamp(1, 31)
}

#[cfg(windows)]
fn civil_days(year: i32, month: u32, day: u32) -> i32 {
    let y = year - i32::from(month <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = month as i32;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + (day as i32) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}
