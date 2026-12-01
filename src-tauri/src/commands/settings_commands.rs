use tauri::{Emitter, State};

use crate::commands::run_blocking;
use crate::domain::settings_models::{AppFullSnapshot, AppSettings, UpdateCheckResult};
use crate::domain::WinThemeError;
use crate::services::app_container::AppContainer;
use crate::services::updater_service;
use crate::services::win32_appearance_service::sync_window_glass_from_container;

#[tauri::command]
pub fn update_app_settings(
    app: tauri::AppHandle,
    state: State<'_, AppContainer>,
    settings: AppSettings,
) -> Result<AppFullSnapshot, WinThemeError> {
    let snap = state.update_app_settings(settings)?;
    let _ = crate::services::auto_switch_service::tray_service::refresh_tray_language(
        &app,
        snap.app_settings.language,
    );
    sync_window_glass_from_container(&app, state.inner());
    Ok(snap)
}

#[tauri::command]
pub fn capture_snapshot_now(
    state: State<'_, AppContainer>,
    reason: String,
) -> Result<AppFullSnapshot, WinThemeError> {
    state.capture_snapshot_now(&reason)
}

#[tauri::command]
pub async fn rollback_last_snapshot(
    app: tauri::AppHandle,
    state: State<'_, AppContainer>,
) -> Result<AppFullSnapshot, WinThemeError> {
    let snap = run_blocking(state.clone(), |c| c.rollback_last_snapshot()).await?;
    sync_window_glass_from_container(&app, state.inner());
    Ok(snap)
}

#[tauri::command]
pub async fn check_app_update(
    app: tauri::AppHandle,
    state: State<'_, AppContainer>,
    custom_url: Option<String>,
    is_manual: bool,
) -> Result<UpdateCheckResult, WinThemeError> {
    let (_, configured_url) = state.current_update_settings();
    let target_url = custom_url
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or(configured_url);

    let result = updater_service::check_for_updates(&target_url, is_manual).await?;
    if result.has_update {
        let _ = app.emit("wintheme://update-available", &result);
    }
    Ok(result)
}

#[tauri::command]
pub async fn install_app_update(
    app: tauri::AppHandle,
    state: State<'_, AppContainer>,
    download_url: String,
    asset_file_name: String,
    latest_version: String,
) -> Result<String, WinThemeError> {
    let downloaded_path = updater_service::download_and_apply_update(
        &download_url,
        &asset_file_name,
        &latest_version,
    )
    .await?;
    state.mark_explicit_quit();
    state.shutdown_all();
    app.exit(0);
    Ok(downloaded_path)
}
