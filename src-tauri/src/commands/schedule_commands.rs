use tauri::State;

use crate::domain::schedule_models::AutoSwitchConfig;
use crate::domain::settings_models::AppFullSnapshot;
use crate::domain::WinThemeError;
use crate::services::app_container::AppContainer;

#[tauri::command]
pub fn update_auto_switch_config(
    state: State<'_, AppContainer>,
    config: AutoSwitchConfig,
) -> Result<AppFullSnapshot, WinThemeError> {
    state.update_auto_switch_config(config)
}

#[tauri::command]
pub fn pause_auto_switch(
    state: State<'_, AppContainer>,
    hours: i64,
) -> Result<AppFullSnapshot, WinThemeError> {
    state.pause_auto_switch(hours)
}

#[tauri::command]
pub fn evaluate_auto_switch_now(
    state: State<'_, AppContainer>,
) -> Result<AppFullSnapshot, WinThemeError> {
    let (_, snapshot) = state.evaluate_auto_switch_tick(true)?;
    Ok(snapshot)
}
