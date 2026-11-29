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
    let args: Vec<String> = std::env::args().collect();
    if let Some(pos) = args.iter().position(|arg| arg == "--live-wallpaper-worker") {
        if let Some(worker_url) = args.get(pos + 1) {
            let _ = services::win32_appearance_service::run_live_wallpaper_worker_mode(worker_url);
        }
        return;
    }

    let start_minimized = args.iter().any(|arg| arg == "--minimized");
    let restore_default = args.iter().any(|arg| arg == "--restore-default");

    let container = AppContainer::new().expect("failed initializing WinTheme data container");
    if restore_default {
        let _ = container.rollback_last_snapshot();
    }

    tauri::Builder::default()
        .manage(container)
        .setup(move |app| {
            tray_service::setup_system_tray(app.handle())?;
            auto_switch_scheduler::spawn_background_scheduler(app.handle().clone());
            auto_switch_scheduler::spawn_background_update_checker(app.handle().clone());

            if let Some(win_cfg) = app.config().app.windows.first() {
                let win = tauri::WebviewWindowBuilder::from_config(app, win_cfg)?
                    .visible(!start_minimized)
                    .build()?;
                if !start_minimized {
                    let _ = win.show();
                    let _ = win.set_focus();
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
            window_control_action
        ])
        .run(tauri::generate_context!())
        .expect("error while running WinTheme desktop application");
}
