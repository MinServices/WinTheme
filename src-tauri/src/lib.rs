pub mod commands;
pub mod domain;
pub mod services;

#[cfg(test)]
pub mod test_support;

use tauri::Manager;

use commands::schedule_commands::{
    evaluate_auto_switch_now, pause_auto_switch, update_auto_switch_config,
};
use commands::settings_commands::{
    capture_snapshot_now, check_app_update, install_app_update, rollback_last_snapshot,
    update_app_settings,
};
use commands::shell_commands::{
    delete_hook_exclusion, emergency_restore_shell, list_running_hook_candidates,
    pick_executable_file, toggle_hook_exclusion, update_shell_settings, upsert_hook_exclusion,
};
use commands::theme_commands::{
    apply_builtin_theme, apply_custom_theme, delete_custom_themes, export_custom_theme_file,
    get_full_snapshot, get_wallpaper_preview, import_theme_file, pick_image_file, pick_theme_file,
    rescan_system_themes, switch_quick_mode, upsert_custom_theme,
};
use commands::window_commands::window_control_action;
use services::app_container::AppContainer;
use services::auto_switch_service::{auto_switch_scheduler, tray_service};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            let _ = std::env::set_current_dir(exe_dir);
        }
    }

    let args: Vec<String> = std::env::args().collect();
    if let Some(pos) = args.iter().position(|arg| arg == "--shell-watchdog") {
        let pid = args
            .get(pos + 1)
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(0);
        services::glass_shell_service::watchdog::run_shell_watchdog_mode(pid);
        return;
    }
    if args.iter().any(|arg| arg == "--emergency-restore") {
        wintheme_ipc::emergency_restore::perform_emergency_shell_restore();
        return;
    }
    if let Some(pos) = args.iter().position(|arg| arg == "--live-wallpaper-worker") {
        if let Some(worker_url) = args.get(pos + 1) {
            let _ = services::win32_appearance_service::run_live_wallpaper_worker_mode(worker_url);
        }
        return;
    }

    let start_minimized = args.iter().any(|arg| arg == "--minimized");
    let restore_default = args.iter().any(|arg| arg == "--restore-default");

    let Some(_app_instance_guard) = acquire_main_instance_guard(!start_minimized) else {
        return;
    };

    let container = AppContainer::new().expect("failed initializing WinTheme data container");
    if restore_default {
        let _ = container.rollback_last_snapshot();
    }

    tauri::Builder::default()
        .manage(container)
        .setup(move |app| {
            tray_service::ensure_system_tray_with_retry(app.handle());
            auto_switch_scheduler::spawn_background_scheduler(app.handle().clone());
            auto_switch_scheduler::spawn_background_update_checker(app.handle().clone());

            if let Some(win_cfg) = app.config().app.windows.first() {
                let win = tauri::WebviewWindowBuilder::from_config(app, win_cfg)?
                    .visible(!start_minimized)
                    .skip_taskbar(start_minimized)
                    .build()?;
                let (surface, app_mode, guard_enabled, live_heavy) =
                    app.state::<AppContainer>().current_window_glass_spec();
                services::win32_appearance_service::apply_window_glass_effect(
                    &win,
                    surface,
                    app_mode,
                    guard_enabled,
                    live_heavy,
                );
                if !start_minimized {
                    let _ = win.show();
                    let _ = win.set_focus();
                } else {
                    let _ = win.hide();
                }
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            let container = window.state::<AppContainer>();
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if container.should_close_to_tray() {
                    api.prevent_close();
                    let _ = window.set_skip_taskbar(true);
                    let _ = window.hide();
                } else {
                    container.shutdown_all();
                }
            } else if matches!(event, tauri::WindowEvent::Destroyed) {
                container.shutdown_all();
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_full_snapshot,
            rescan_system_themes,
            apply_builtin_theme,
            switch_quick_mode,
            upsert_custom_theme,
            delete_custom_themes,
            apply_custom_theme,
            export_custom_theme_file,
            import_theme_file,
            pick_image_file,
            pick_theme_file,
            get_wallpaper_preview,
            update_auto_switch_config,
            pause_auto_switch,
            evaluate_auto_switch_now,
            update_app_settings,
            capture_snapshot_now,
            rollback_last_snapshot,
            check_app_update,
            install_app_update,
            window_control_action,
            update_shell_settings,
            upsert_hook_exclusion,
            toggle_hook_exclusion,
            delete_hook_exclusion,
            list_running_hook_candidates,
            pick_executable_file,
            emergency_restore_shell
        ])
        .run(tauri::generate_context!())
        .expect("error while running WinTheme desktop application");
}

#[cfg(windows)]
struct AppInstanceMutex(windows::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl Drop for AppInstanceMutex {
    fn drop(&mut self) {
        if !self.0.is_invalid() && !self.0 .0.is_null() {
            unsafe {
                let _ = windows::Win32::Foundation::CloseHandle(self.0);
            }
        }
    }
}

#[cfg(windows)]
fn acquire_main_instance_guard(focus_existing: bool) -> Option<AppInstanceMutex> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE,
    };

    let mutex_name: Vec<u16> = "Local\\WinThemeAppSingleInstance_v1\0".encode_utf16().collect();
    let Ok(handle) = (unsafe { CreateMutexW(None, false, PCWSTR(mutex_name.as_ptr())) }) else {
        return None;
    };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe {
            let _ = CloseHandle(handle);
        }
        if focus_existing {
            let title: Vec<u16> = "WinTheme\0".encode_utf16().collect();
            if let Ok(hwnd) = unsafe { FindWindowW(PCWSTR::null(), PCWSTR(title.as_ptr())) } {
                if !hwnd.0.is_null() {
                    unsafe {
                        let _ = ShowWindow(hwnd, SW_RESTORE);
                        let _ = SetForegroundWindow(hwnd);
                    }
                }
            }
        }
        return None;
    }
    Some(AppInstanceMutex(handle))
}

#[cfg(not(windows))]
fn acquire_main_instance_guard(_focus_existing: bool) -> Option<()> {
    Some(())
}
