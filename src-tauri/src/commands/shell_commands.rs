use tauri::State;

use crate::commands::run_blocking;
use crate::domain::settings_models::AppFullSnapshot;
use crate::domain::shell_models::{
    HookExclusionUpsertInput, RunningAppCandidate, ShellSettings,
};
use crate::domain::WinThemeError;
use crate::services::app_container::AppContainer;
use crate::services::win32_appearance_service::{pick_file_with_dialog, DialogFilterKind};

#[tauri::command]
pub async fn update_shell_settings(
    state: State<'_, AppContainer>,
    settings: ShellSettings,
) -> Result<AppFullSnapshot, WinThemeError> {
    run_blocking(state, move |c| c.update_shell_settings(settings)).await
}

#[tauri::command]
pub async fn upsert_hook_exclusion(
    state: State<'_, AppContainer>,
    input: HookExclusionUpsertInput,
) -> Result<AppFullSnapshot, WinThemeError> {
    run_blocking(state, move |c| c.upsert_hook_exclusion(input)).await
}

#[tauri::command]
pub async fn toggle_hook_exclusion(
    state: State<'_, AppContainer>,
    id: String,
    enabled: bool,
) -> Result<AppFullSnapshot, WinThemeError> {
    run_blocking(state, move |c| c.toggle_hook_exclusion(&id, enabled)).await
}

#[tauri::command]
pub async fn delete_hook_exclusion(
    state: State<'_, AppContainer>,
    id: String,
) -> Result<AppFullSnapshot, WinThemeError> {
    run_blocking(state, move |c| c.delete_hook_exclusion(&id)).await
}

#[tauri::command]
pub async fn list_running_hook_candidates(
    state: State<'_, AppContainer>,
) -> Result<Vec<RunningAppCandidate>, WinThemeError> {
    run_blocking(state, |c| c.list_running_hook_candidates()).await
}

#[tauri::command]
pub fn pick_executable_file() -> Option<String> {
    pick_file_with_dialog(DialogFilterKind::Executables)
}

#[tauri::command]
pub async fn emergency_restore_shell(
    state: State<'_, AppContainer>,
) -> Result<AppFullSnapshot, WinThemeError> {
    run_blocking(state, |c| c.emergency_restore_shell()).await
}
