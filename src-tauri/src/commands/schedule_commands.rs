use tauri::State;

use crate::commands::run_blocking;
use crate::domain::schedule_models::AutoSwitchConfig;
use crate::domain::settings_models::AppFullSnapshot;
use crate::domain::WinThemeError;
use crate::services::app_container::AppContainer;

#[tauri::command]
pub async fn update_auto_switch_config(
    state: State<'_, AppContainer>,
    config: AutoSwitchConfig,
) -> Result<AppFullSnapshot, WinThemeError> {
    run_blocking(state, move |c| c.update_auto_switch_config(config)).await
}

#[tauri::command]
pub fn pause_auto_switch(
    state: State<'_, AppContainer>,
    hours: i64,
) -> Result<AppFullSnapshot, WinThemeError> {
    state.pause_auto_switch(hours)
}

#[tauri::command]
pub async fn evaluate_auto_switch_now(
    state: State<'_, AppContainer>,
) -> Result<AppFullSnapshot, WinThemeError> {
    run_blocking(state, |c| {
        let (_, snapshot) = c.evaluate_auto_switch_tick(true)?;
        Ok(snapshot)
    })
    .await
}
