use tauri::{State, WebviewWindow};

use crate::domain::WinThemeError;
use crate::services::app_container::AppContainer;

#[tauri::command]
pub fn window_control_action(
    window: WebviewWindow,
    state: State<'_, AppContainer>,
    action: String,
) -> Result<bool, WinThemeError> {
    match action.as_str() {
        "minimize" => {
            window
                .minimize()
                .map_err(|e| WinThemeError::Win32(e.to_string()))?;
            Ok(false)
        }
        "hide_to_tray" => {
            window
                .hide()
                .map_err(|e| WinThemeError::Win32(e.to_string()))?;
            Ok(false)
        }
        "toggle_fullscreen" => {
            let currently_max = window
                .is_maximized()
                .map_err(|e| WinThemeError::Win32(e.to_string()))?;
            if currently_max {
                window
                    .unmaximize()
                    .map_err(|e| WinThemeError::Win32(e.to_string()))?;
                Ok(false)
            } else {
                window
                    .maximize()
                    .map_err(|e| WinThemeError::Win32(e.to_string()))?;
                Ok(true)
            }
        }
        "start_drag" => {
            window
                .start_dragging()
                .map_err(|e| WinThemeError::Win32(e.to_string()))?;
            Ok(false)
        }
        "close" => {
            if state.should_close_to_tray() {
                window
                    .hide()
                    .map_err(|e| WinThemeError::Win32(e.to_string()))?;
            } else {
                state.mark_explicit_quit();
                window
                    .close()
                    .map_err(|e| WinThemeError::Win32(e.to_string()))?;
            }
            Ok(false)
        }
        other => Err(WinThemeError::InvalidInput(format!(
            "unsupported window action: {other}"
        ))),
    }
}
