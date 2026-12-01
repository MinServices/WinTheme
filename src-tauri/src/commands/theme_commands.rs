use tauri::State;

use crate::commands::run_blocking;
use crate::domain::settings_models::AppFullSnapshot;
use crate::domain::theme_models::{CustomThemeRecord, CustomThemeUpsertInput, ThemeMode};
use crate::domain::WinThemeError;
use crate::services::app_container::AppContainer;
use crate::services::win32_appearance_service::{
    pick_file_with_dialog, sync_window_glass_from_container, DialogFilterKind,
};

#[tauri::command]
pub fn get_full_snapshot(state: State<'_, AppContainer>) -> Result<AppFullSnapshot, WinThemeError> {
    state.build_full_snapshot(false)
}

#[tauri::command]
pub fn rescan_system_themes(
    state: State<'_, AppContainer>,
) -> Result<AppFullSnapshot, WinThemeError> {
    state.build_full_snapshot(true)
}

#[tauri::command]
pub async fn apply_builtin_theme(
    app: tauri::AppHandle,
    state: State<'_, AppContainer>,
    theme_id: String,
    method: String,
) -> Result<AppFullSnapshot, WinThemeError> {
    let snap = run_blocking(state.clone(), move |c| c.apply_builtin_theme(&theme_id, &method)).await?;
    sync_window_glass_from_container(&app, state.inner());
    Ok(snap)
}

#[tauri::command]
pub async fn switch_quick_mode(
    app: tauri::AppHandle,
    state: State<'_, AppContainer>,
    mode: ThemeMode,
) -> Result<AppFullSnapshot, WinThemeError> {
    let snap = run_blocking(state.clone(), move |c| c.switch_quick_mode(mode)).await?;
    sync_window_glass_from_container(&app, state.inner());
    Ok(snap)
}

#[tauri::command]
pub fn upsert_custom_theme(
    state: State<'_, AppContainer>,
    input: CustomThemeUpsertInput,
) -> Result<AppFullSnapshot, WinThemeError> {
    state.upsert_custom_theme(input)
}

#[tauri::command]
pub fn delete_custom_themes(
    state: State<'_, AppContainer>,
    ids: Vec<String>,
) -> Result<AppFullSnapshot, WinThemeError> {
    state.delete_custom_themes(&ids)
}

#[tauri::command]
pub async fn apply_custom_theme(
    app: tauri::AppHandle,
    state: State<'_, AppContainer>,
    id: String,
    phase: Option<ThemeMode>,
) -> Result<AppFullSnapshot, WinThemeError> {
    let snap = run_blocking(state.clone(), move |c| c.apply_custom_theme(&id, phase)).await?;
    sync_window_glass_from_container(&app, state.inner());
    Ok(snap)
}

#[tauri::command]
pub fn export_custom_theme_file(
    state: State<'_, AppContainer>,
    id: String,
    target_dir: Option<String>,
) -> Result<CustomThemeRecord, WinThemeError> {
    state.export_custom_theme_file(&id, target_dir.as_deref())
}

#[tauri::command]
pub fn import_theme_file(
    state: State<'_, AppContainer>,
    file_path: String,
) -> Result<AppFullSnapshot, WinThemeError> {
    state.import_theme_file(&file_path)
}

#[tauri::command]
pub fn pick_image_file() -> Option<String> {
    pick_file_with_dialog(DialogFilterKind::Images)
}

#[tauri::command]
pub fn pick_theme_file() -> Option<String> {
    pick_file_with_dialog(DialogFilterKind::ThemeFiles)
}

#[tauri::command]
pub fn get_wallpaper_preview(
    state: State<'_, AppContainer>,
    path: String,
) -> Result<Option<String>, WinThemeError> {
    state.get_wallpaper_preview(&path)
}
