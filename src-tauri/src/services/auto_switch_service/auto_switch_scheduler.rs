use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager};

use crate::domain::schedule_models::{AutoSwitchConfig, AutoSwitchMode, SolarScheduleComputation};
use crate::domain::theme_models::{LiveSystemAppearance, ThemeMode};
use crate::services::app_container::AppContainer;

/// Pure transition decision produced by evaluating schedule, context guards, and live system polarity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransitionDecision {
    NoChange,
    DeferredFullscreen,
    SwitchTo(ThemeMode),
}

/// Maps Windows `UsesLightTheme` boolean into a `ThemeMode`.
pub fn mode_from_light_flag(uses_light: bool) -> ThemeMode {
    if uses_light {
        ThemeMode::Light
    } else {
        ThemeMode::Dark
    }
}

/// Evaluates whether an automatic transition should trigger right now.
pub fn evaluate_transition_decision(
    config: &AutoSwitchConfig,
    solar: &SolarScheduleComputation,
    live: &LiveSystemAppearance,
    now_epoch_ms: i64,
    force_even_if_matching: bool,
) -> TransitionDecision {
    if !config.enabled || matches!(config.mode, AutoSwitchMode::Off) {
        return TransitionDecision::NoChange;
    }
    if config.paused_until_epoch_ms > now_epoch_ms {
        return TransitionDecision::NoChange;
    }
    if !force_even_if_matching && config.pause_on_fullscreen && live.is_fullscreen_busy {
        return TransitionDecision::DeferredFullscreen;
    }

    let mut desired = solar.target_phase;
    if config.dark_on_battery_saver && live.on_battery {
        desired = ThemeMode::Dark;
    }

    let system_mode = mode_from_light_flag(live.system_uses_light);
    let app_mode = mode_from_light_flag(live.apps_use_light);

    if !force_even_if_matching && desired == system_mode && desired == app_mode {
        return TransitionDecision::NoChange;
    }

    TransitionDecision::SwitchTo(desired)
}

/// Starts the background Tokio scheduler ticker (1.5s startup sync + 5s interval) bound to Tauri AppHandle.
pub fn spawn_background_scheduler(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        // Wait briefly so tray and window initialization finish before the initial schedule sync.
        tokio::time::sleep(Duration::from_millis(1500)).await;
        run_scheduler_tick(&app);

        let mut ticker = tokio::time::interval(Duration::from_secs(5));
        ticker.tick().await;
        loop {
            ticker.tick().await;
            run_scheduler_tick(&app);
        }
    });
}

fn run_scheduler_tick(app: &AppHandle) {
    let container = app.state::<AppContainer>().inner().clone();
    container.heal_glass_shell_if_needed();
    let Some(Ok((changed, snapshot))) = container.try_evaluate_auto_switch_tick(false) else {
        return;
    };
    if changed {
        crate::services::win32_appearance_service::sync_window_glass_from_container(
            app,
            &container,
        );
        let _ = app.emit("wintheme://state-updated", &snapshot);
    }
}

/// Checks GitHub/S3 update feed silently at startup and every 6 hours (like DeskFrame).
pub fn spawn_background_update_checker(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(20)).await;
        let mut ticker = tokio::time::interval(Duration::from_secs(6 * 3600));
        loop {
            ticker.tick().await;
            let container = app.state::<AppContainer>().inner().clone();
            let (auto_check, feed_url) = container.current_update_settings();
            if !auto_check {
                continue;
            }
            if let Ok(result) = crate::services::updater_service::check_for_updates(&feed_url, false).await {
                if result.has_update {
                    let _ = app.emit("wintheme://update-available", &result);
                }
            }
        }
    });
}
