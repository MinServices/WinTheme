use tauri::State;

use crate::domain::WinThemeError;
use crate::services::app_container::AppContainer;

pub mod schedule_commands;
pub mod settings_commands;
pub mod shell_commands;
pub mod theme_commands;
pub mod window_commands;

pub(crate) async fn run_blocking<T, F>(
    state: State<'_, AppContainer>,
    task: F,
) -> Result<T, WinThemeError>
where
    T: Send + 'static,
    F: FnOnce(AppContainer) -> Result<T, WinThemeError> + Send + 'static,
{
    let container = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || task(container))
        .await
        .map_err(|err| WinThemeError::Win32(format!("background theme task failed: {err}")))?
}
