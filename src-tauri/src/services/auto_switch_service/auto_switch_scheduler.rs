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
    if config.pause_on_fullscreen && live.is_fullscreen_busy {
        return TransitionDecision::DeferredFullscreen;
    }

    let mut desired = solar.target_phase;
    if config.dark_on_battery_saver && live.on_battery {
        desired = ThemeMode::Dark;
    }

    let current = if live.system_uses_light {
        ThemeMode::Light
    } else {
        ThemeMode::Dark
    };

    if !force_even_if_matching && desired == current {
        return TransitionDecision::NoChange;
    }

    TransitionDecision::SwitchTo(desired)
}

/// Starts the background Tokio scheduler ticker (30s interval) bound to Tauri AppHandle.
pub fn spawn_background_scheduler(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_secs(30));
        // Skip first immediate tick so startup renders promptly without blocking.
        ticker.tick().await;
        loop {
            ticker.tick().await;
            let container = app.state::<AppContainer>().inner().clone();
            if let Ok((changed, snapshot)) = container.evaluate_auto_switch_tick(false) {
                if changed {
                    let _ = app.emit("wintheme://state-updated", &snapshot);
                }
            }
        }
    });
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
