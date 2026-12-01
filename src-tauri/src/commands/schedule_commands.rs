use tauri::State;

use crate::commands::run_blocking;
use crate::domain::schedule_models::AutoSwitchConfig;
use crate::domain::settings_models::AppFullSnapshot;
use crate::domain::WinThemeError;
use crate::services::app_container::AppContainer;
use crate::services::win32_appearance_service::sync_window_glass_from_container;

#[tauri::command]
pub async fn update_auto_switch_config(
    app: tauri::AppHandle,
    state: State<'_, AppContainer>,
    config: AutoSwitchConfig,
) -> Result<AppFullSnapshot, WinThemeError> {
    let snap = run_blocking(state.clone(), move |c| c.update_auto_switch_config(config)).await?;
    sync_window_glass_from_container(&app, state.inner());
    Ok(snap)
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
    app: tauri::AppHandle,
    state: State<'_, AppContainer>,
) -> Result<AppFullSnapshot, WinThemeError> {
    let snap = run_blocking(state.clone(), |c| {
        let (_, snapshot) = c.evaluate_auto_switch_tick(true)?;
        Ok(snapshot)
    })
    .await?;
    sync_window_glass_from_container(&app, state.inner());
    Ok(snap)
}
