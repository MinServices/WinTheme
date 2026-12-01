use std::sync::atomic::{AtomicBool, Ordering};

use tauri::menu::{Menu, MenuBuilder, MenuItemBuilder, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Wry};

use crate::domain::settings_models::SupportedLanguage;
use crate::domain::theme_models::ThemeMode;
use crate::domain::WinThemeError;
use crate::services::app_container::AppContainer;

const TRAY_ID: &str = "wintheme-tray";
const MENU_OPEN: &str = "tray_open_app";
const MENU_CHECK_UPDATE: &str = "tray_check_update";
const MENU_LIGHT: &str = "tray_switch_light";
const MENU_DARK: &str = "tray_switch_dark";
const MENU_TOGGLE_AUTO: &str = "tray_toggle_auto";
const MENU_PAUSE_1H: &str = "tray_pause_1h";
const MENU_ROLLBACK: &str = "tray_rollback_snapshot";
const MENU_QUIT: &str = "tray_quit_app";

static TRAY_ACTION_IN_FLIGHT: AtomicBool = AtomicBool::new(false);

/// Localized text table for System Tray tooltip and context menu items.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrayLocalizedLabels {
    pub tooltip: &'static str,
    pub open: &'static str,
    pub check_update: &'static str,
    pub switch_light: &'static str,
    pub switch_dark: &'static str,
    pub toggle_auto: &'static str,
    pub pause_1h: &'static str,
    pub rollback: &'static str,
    pub quit: &'static str,
}

/// Returns localized System Tray menu & tooltip strings for the selected interface language.
pub fn labels_for_language(lang: SupportedLanguage) -> TrayLocalizedLabels {
    match lang {
        SupportedLanguage::Vi => TrayLocalizedLabels {
            tooltip: "WinTheme — Quản lý giao diện Windows",
            open: "Mở WinTheme",
            check_update: "Kiểm tra cập nhật...",
            switch_light: "Chế độ Sáng",
            switch_dark: "Chế độ Tối",
            toggle_auto: "Tự động chuyển giao diện",
            pause_1h: "Tạm dừng 1 giờ",
            rollback: "Khôi phục bản lưu",
            quit: "Thoát",
        },
        SupportedLanguage::En => TrayLocalizedLabels {
            tooltip: "WinTheme — Windows Theme Manager",
            open: "Open WinTheme",
            check_update: "Check for Updates...",
            switch_light: "Light Mode",
            switch_dark: "Dark Mode",
            toggle_auto: "Auto-Switch",
            pause_1h: "Pause 1 Hour",
            rollback: "Restore Backup",
            quit: "Quit",
        },
    }
}

fn build_tray_menu(app: &AppHandle, lang: SupportedLanguage) -> Result<Menu<Wry>, WinThemeError> {
    let labels = labels_for_language(lang);
    MenuBuilder::new(app)
        .item(
            &MenuItemBuilder::with_id(MENU_OPEN, labels.open)
                .build(app)
                .map_err(map_tauri_err)?,
        )
        .item(
            &MenuItemBuilder::with_id(MENU_CHECK_UPDATE, labels.check_update)
                .build(app)
                .map_err(map_tauri_err)?,
        )
        .item(&PredefinedMenuItem::separator(app).map_err(map_tauri_err)?)
        .item(
            &MenuItemBuilder::with_id(MENU_LIGHT, labels.switch_light)
                .build(app)
                .map_err(map_tauri_err)?,
        )
        .item(
            &MenuItemBuilder::with_id(MENU_DARK, labels.switch_dark)
                .build(app)
                .map_err(map_tauri_err)?,
        )
        .item(&PredefinedMenuItem::separator(app).map_err(map_tauri_err)?)
        .item(
            &MenuItemBuilder::with_id(MENU_TOGGLE_AUTO, labels.toggle_auto)
                .build(app)
                .map_err(map_tauri_err)?,
        )
        .item(
            &MenuItemBuilder::with_id(MENU_PAUSE_1H, labels.pause_1h)
                .build(app)
                .map_err(map_tauri_err)?,
        )
        .item(
            &MenuItemBuilder::with_id(MENU_ROLLBACK, labels.rollback)
                .build(app)
                .map_err(map_tauri_err)?,
        )
        .item(&PredefinedMenuItem::separator(app).map_err(map_tauri_err)?)
        .item(
            &MenuItemBuilder::with_id(MENU_QUIT, labels.quit)
                .build(app)
                .map_err(map_tauri_err)?,
        )
        .build()
        .map_err(map_tauri_err)
}

/// Initializes the System Tray icon immediately, or retries asynchronously during early Windows logon
/// when Explorer's notification host is not yet ready.
pub fn ensure_system_tray_with_retry(app: &AppHandle) {
    if app.tray_by_id(TRAY_ID).is_some() || setup_system_tray(app).is_ok() {
        return;
    }
    let app_handle = app.clone();
    tauri::async_runtime::spawn(async move {
        for _ in 0..30 {
            tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
            if app_handle.tray_by_id(TRAY_ID).is_some() || setup_system_tray(&app_handle).is_ok() {
                break;
            }
        }
    });
}

/// Initializes the Windows System Tray Icon with localized menu actions and window restoration.
pub fn setup_system_tray(app: &AppHandle) -> Result<(), WinThemeError> {
    let lang = app.state::<AppContainer>().current_language();
    let labels = labels_for_language(lang);
    let menu = build_tray_menu(app, lang)?;

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip(labels.tooltip)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app_handle, event| handle_tray_menu_event(app_handle, event.id().as_ref()))
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_and_focus_main_window(tray.app_handle());
            } else if let TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            } = event
            {
                show_and_focus_main_window(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder.build(app).map_err(map_tauri_err)?;
    Ok(())
}

/// Rebuilds the System Tray context menu and tooltip when the app language changes.
pub fn refresh_tray_language(app: &AppHandle, lang: SupportedLanguage) -> Result<(), WinThemeError> {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return Ok(());
    };
    let labels = labels_for_language(lang);
    let menu = build_tray_menu(app, lang)?;
    tray.set_menu(Some(menu)).map_err(map_tauri_err)?;
    tray.set_tooltip(Some(labels.tooltip))
        .map_err(map_tauri_err)?;
    Ok(())
}

/// Restores and focuses the main WinTheme window from the System Tray.
pub fn show_and_focus_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.set_skip_taskbar(false);
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
}

fn handle_tray_menu_event(app: &AppHandle, item_id: &str) {
    let container = app.state::<AppContainer>().inner().clone();
    match item_id {
        MENU_OPEN => show_and_focus_main_window(app),
        MENU_CHECK_UPDATE => {
            show_and_focus_main_window(app);
            let app_handle = app.clone();
            let (_, feed_url) = container.current_update_settings();
            tauri::async_runtime::spawn(async move {
                match crate::services::updater_service::check_for_updates(&feed_url, true).await {
                    Ok(result) => {
                        let _ = app_handle.emit("wintheme://update-check-result", &result);
                    }
                    Err(err) => {
                        let _ = app_handle.emit("wintheme://update-check-error", err.to_string());
                    }
                }
            });
        }
        MENU_LIGHT => spawn_tray_theme_task(app, container, |c| c.switch_quick_mode(ThemeMode::Light)),
        MENU_DARK => spawn_tray_theme_task(app, container, |c| c.switch_quick_mode(ThemeMode::Dark)),
        MENU_TOGGLE_AUTO => {
            spawn_tray_theme_task(app, container, |c| c.toggle_auto_switch_from_tray())
        }
        MENU_PAUSE_1H => spawn_tray_theme_task(app, container, |c| c.pause_auto_switch(1)),
        MENU_ROLLBACK => spawn_tray_theme_task(app, container, |c| c.rollback_last_snapshot()),
        MENU_QUIT => {
            container.mark_explicit_quit();
            container.shutdown_all();
            app.exit(0);
        }
        _ => {}
    }
}

fn spawn_tray_theme_task<F>(app: &AppHandle, container: AppContainer, op: F)
where
    F: FnOnce(AppContainer) -> Result<crate::domain::settings_models::AppFullSnapshot, WinThemeError>
        + Send
        + 'static,
{
    if TRAY_ACTION_IN_FLIGHT
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    let app_handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let result = tauri::async_runtime::spawn_blocking(move || op(container)).await;
        TRAY_ACTION_IN_FLIGHT.store(false, Ordering::SeqCst);
        if let Ok(Ok(snap)) = result {
            let state_ref = app_handle.state::<AppContainer>();
            crate::services::win32_appearance_service::sync_window_glass_from_container(
                &app_handle,
                state_ref.inner(),
            );
            let _ = app_handle.emit("wintheme://state-updated", &snap);
        }
    });
}

fn map_tauri_err(err: tauri::Error) -> WinThemeError {
    WinThemeError::Win32(err.to_string())
}
