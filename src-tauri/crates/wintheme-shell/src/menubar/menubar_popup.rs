use core::ffi::c_void;

use windows::core::{PCSTR, PCWSTR};
use windows::Win32::Foundation::{BOOL, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
    GetWindowThreadProcessId, IsIconic, IsWindow, IsZoomed, PostMessageW, RegisterClassW,
    SetForegroundWindow, ShowWindow, ShowWindowAsync, TrackPopupMenuEx, HMENU, MF_CHECKED,
    MF_DISABLED, MF_GRAYED, MF_POPUP, MF_SEPARATOR, MF_STRING, SW_HIDE, SW_MAXIMIZE, SW_MINIMIZE,
    SW_RESTORE, SW_SHOW, SW_SHOWNA, SW_SHOWNORMAL, TPM_LEFTALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON,
    TPM_TOPALIGN, WM_CLOSE, WM_NULL, WNDCLASSW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use super::app_menu_reader::{
    is_desktop_or_shell_window, HmenuPopupPayload, PopupDispatchTarget, PopupMenuNode,
};
use super::system_sensors::trigger_start_menu;

const CMD_START_MENU: usize = 101;
const CMD_SETTINGS: usize = 102;
const CMD_TASKMGR: usize = 103;
const CMD_LOCK_SCREEN: usize = 104;

const CMD_APP_FRONT: usize = 201;
const CMD_APP_MINIMIZE: usize = 202;
const CMD_APP_MAX_RESTORE: usize = 203;
const CMD_APP_OPEN_LOCATION: usize = 204;
const CMD_APP_CLOSE: usize = 205;

const CMD_DESK_EXPLORER: usize = 301;
const CMD_DESK_DISPLAY: usize = 302;
const CMD_DESK_PERSONALIZE: usize = 303;

unsafe extern "system" fn popup_owner_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

/// Creates a dedicated hidden 1x1 popup owner window without `WS_EX_NOACTIVATE` so `TrackPopupMenuEx` dismisses reliably.
pub fn create_popup_owner_window() -> Option<HWND> {
    let hinst: HINSTANCE = unsafe { GetModuleHandleW(None) }.ok()?.into();
    let cls_w: Vec<u16> = "WinThemeMenuPopupOwner\0".encode_utf16().collect();
    let wc = WNDCLASSW {
        lpfnWndProc: Some(popup_owner_wnd_proc),
        hInstance: hinst,
        lpszClassName: PCWSTR(cls_w.as_ptr()),
        ..Default::default()
    };
    let _ = unsafe { RegisterClassW(&wc) };
    unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            PCWSTR(cls_w.as_ptr()),
            PCWSTR::null(),
            WS_POPUP,
            -32_000,
            -32_000,
            1,
            1,
            None,
            None,
            hinst,
            None,
        )
    }
    .ok()
}

/// Recursively builds a temporary native Win32 popup `HMENU` paired with 1-based leaf dispatch metadata.
pub fn build_popup_hmenu(nodes: &[PopupMenuNode]) -> Option<(HMENU, Vec<PopupDispatchTarget>)> {
    let root = unsafe { CreatePopupMenu() }.ok()?;
    let mut actions = Vec::new();
    append_nodes_recursive(root, nodes, &mut actions);
    Some((root, actions))
}

fn append_nodes_recursive(
    menu: HMENU,
    nodes: &[PopupMenuNode],
    actions: &mut Vec<PopupDispatchTarget>,
) {
    for node in nodes {
        match node {
            PopupMenuNode::Separator => {
                let _ = unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null()) };
            }
            PopupMenuNode::Leaf {
                label,
                disabled,
                checked,
                target,
                ..
            } => {
                let cmd_id = actions.len() + 1;
                actions.push(*target);
                let mut flags = MF_STRING;
                if *disabled {
                    flags |= MF_GRAYED | MF_DISABLED;
                }
                if *checked {
                    flags |= MF_CHECKED;
                }
                let wide: Vec<u16> = label.encode_utf16().chain(core::iter::once(0)).collect();
                let _ = unsafe { AppendMenuW(menu, flags, cmd_id, PCWSTR(wide.as_ptr())) };
            }
            PopupMenuNode::Submenu {
                label,
                disabled,
                children,
            } => {
                let Ok(sub) = (unsafe { CreatePopupMenu() }) else {
                    continue;
                };
                append_nodes_recursive(sub, children, actions);
                let mut flags = MF_POPUP | MF_STRING;
                if *disabled || children.is_empty() {
                    flags |= MF_GRAYED | MF_DISABLED;
                }
                let wide: Vec<u16> = label.encode_utf16().chain(core::iter::once(0)).collect();
                if unsafe { AppendMenuW(menu, flags, sub.0 as usize, PCWSTR(wide.as_ptr())) }.is_err()
                {
                    let _ = unsafe { DestroyMenu(sub) };
                }
            }
        }
    }
}

/// Displays a hydrated Win32 `HMENU` popup dropdown and returns the selected leaf dispatch target.
pub fn show_hmenu_popup_menu(
    popup_hwnd: HWND,
    payload: &HmenuPopupPayload,
) -> Option<PopupDispatchTarget> {
    let (hpopup, actions) = build_popup_hmenu(&payload.items)?;
    let chosen = run_owned_popup_menu(
        popup_hwnd,
        payload.target_hwnd,
        hpopup,
        payload.anchor_x,
        payload.anchor_y,
        payload.is_dark,
    );
    let _ = unsafe { DestroyMenu(hpopup) };
    if chosen == 0 {
        return None;
    }
    actions.get((chosen - 1) as usize).copied()
}

/// Displays real system menu actions under the top-left Bento icon pill.
pub fn show_system_logo_popup(
    popup_hwnd: HWND,
    restore_hwnd: isize,
    anchor_x: i32,
    anchor_y: i32,
    is_dark: bool,
) {
    let Ok(menu) = (unsafe { CreatePopupMenu() }) else {
        return;
    };
    append_simple_item(menu, CMD_START_MENU, "Start Menu", false);
    let _ = unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null()) };
    append_simple_item(menu, CMD_SETTINGS, "Windows Settings...", false);
    append_simple_item(menu, CMD_TASKMGR, "Task Manager", false);
    let _ = unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null()) };
    append_simple_item(menu, CMD_LOCK_SCREEN, "Lock Screen", false);

    let chosen = run_owned_popup_menu(popup_hwnd, restore_hwnd, menu, anchor_x, anchor_y, is_dark);
    let _ = unsafe { DestroyMenu(menu) };

    match chosen as usize {
        CMD_START_MENU => trigger_start_menu(),
        CMD_SETTINGS => shell_open("open", "ms-settings:", None),
        CMD_TASKMGR => shell_open("open", "taskmgr.exe", None),
        CMD_LOCK_SCREEN => lock_workstation(),
        _ => {}
    }
}

/// Displays real window management actions under the bold active application name pill.
pub fn show_active_app_popup(
    popup_hwnd: HWND,
    target_hwnd: isize,
    anchor_x: i32,
    anchor_y: i32,
    is_dark: bool,
) {
    let Ok(menu) = (unsafe { CreatePopupMenu() }) else {
        return;
    };
    let valid_app = target_hwnd != 0
        && !is_desktop_or_shell_window(target_hwnd)
        && unsafe { IsWindow(HWND(target_hwnd as *mut c_void)) }.as_bool();

    if !valid_app {
        append_simple_item(menu, CMD_DESK_EXPLORER, "Open File Explorer", false);
        append_simple_item(menu, CMD_DESK_DISPLAY, "Display Settings...", false);
        append_simple_item(menu, CMD_DESK_PERSONALIZE, "Personalize...", false);
        let chosen = run_owned_popup_menu(popup_hwnd, 0, menu, anchor_x, anchor_y, is_dark);
        let _ = unsafe { DestroyMenu(menu) };
        match chosen as usize {
            CMD_DESK_EXPLORER => shell_open("open", "explorer.exe", None),
            CMD_DESK_DISPLAY => shell_open("open", "ms-settings:display", None),
            CMD_DESK_PERSONALIZE => shell_open("open", "ms-settings:personalization", None),
            _ => {}
        }
        return;
    }

    let hwnd = HWND(target_hwnd as *mut c_void);
    let zoomed = unsafe { IsZoomed(hwnd) }.as_bool();
    let exe_path = resolve_process_exe_path(hwnd);

    append_simple_item(menu, CMD_APP_FRONT, "Bring to Front", false);
    append_simple_item(menu, CMD_APP_MINIMIZE, "Minimize", false);
    append_simple_item(menu, CMD_APP_MAX_RESTORE, if zoomed { "Restore" } else { "Maximize" }, false);
    let _ = unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null()) };
    append_simple_item(menu, CMD_APP_OPEN_LOCATION, "Open File Location", exe_path.is_none());
    let _ = unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null()) };
    append_simple_item(menu, CMD_APP_CLOSE, "Close Window", false);

    let chosen = run_owned_popup_menu(popup_hwnd, target_hwnd, menu, anchor_x, anchor_y, is_dark);
    let _ = unsafe { DestroyMenu(menu) };

    match chosen as usize {
        CMD_APP_FRONT => {
            if unsafe { IsIconic(hwnd) }.as_bool() {
                let _ = unsafe { ShowWindowAsync(hwnd, SW_RESTORE) };
            } else {
                let _ = unsafe { ShowWindowAsync(hwnd, SW_SHOW) };
            }
            let _ = unsafe { SetForegroundWindow(hwnd) };
        }
        CMD_APP_MINIMIZE => {
            let _ = unsafe { ShowWindowAsync(hwnd, SW_MINIMIZE) };
        }
        CMD_APP_MAX_RESTORE => {
            let cmd = if unsafe { IsZoomed(hwnd) }.as_bool() {
                SW_RESTORE
            } else {
                SW_MAXIMIZE
            };
            let _ = unsafe { ShowWindowAsync(hwnd, cmd) };
            let _ = unsafe { SetForegroundWindow(hwnd) };
        }
        CMD_APP_OPEN_LOCATION => {
            if let Some(path) = exe_path {
                if std::path::Path::new(&path).is_file() {
                    let arg = format!("/select,\"{path}\"");
                    shell_open("open", "explorer.exe", Some(&arg));
                }
            }
        }
        CMD_APP_CLOSE => {
            let _ = unsafe { PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0)) };
        }
        _ => {}
    }
}

fn append_simple_item(menu: HMENU, id: usize, label: &str, disabled: bool) {
    let flags = if disabled {
        MF_STRING | MF_GRAYED | MF_DISABLED
    } else {
        MF_STRING
    };
    let wide: Vec<u16> = label.encode_utf16().chain(core::iter::once(0)).collect();
    let _ = unsafe { AppendMenuW(menu, flags, id, PCWSTR(wide.as_ptr())) };
}

fn run_owned_popup_menu(
    popup_hwnd: HWND,
    restore_hwnd: isize,
    menu: HMENU,
    anchor_x: i32,
    anchor_y: i32,
    is_dark: bool,
) -> u32 {
    if popup_hwnd.0.is_null() {
        return 0;
    }
    sync_popup_dark_mode(is_dark);
    unsafe {
        let _ = ShowWindow(popup_hwnd, SW_SHOWNA);
        let _ = SetForegroundWindow(popup_hwnd);
    }
    let flags = TPM_RETURNCMD.0 | TPM_LEFTALIGN.0 | TPM_TOPALIGN.0 | TPM_RIGHTBUTTON.0;
    let chosen = unsafe { TrackPopupMenuEx(menu, flags, anchor_x, anchor_y, popup_hwnd, None) }.0 as u32;
    unsafe {
        let _ = PostMessageW(popup_hwnd, WM_NULL, WPARAM(0), LPARAM(0));
        let _ = ShowWindow(popup_hwnd, SW_HIDE);
        if restore_hwnd != 0 {
            let rh = HWND(restore_hwnd as *mut c_void);
            if IsWindow(rh).as_bool() {
                let _ = SetForegroundWindow(rh);
            }
        }
    }
    chosen
}

fn sync_popup_dark_mode(is_dark: bool) {
    type SetPreferredAppModeFn = unsafe extern "system" fn(i32) -> i32;
    type FlushMenuThemesFn = unsafe extern "system" fn();

    let mod_w: Vec<u16> = "uxtheme.dll\0".encode_utf16().collect();
    let Ok(hmod) = (unsafe { GetModuleHandleW(PCWSTR(mod_w.as_ptr())) }) else {
        return;
    };
    if let Some(p135) = unsafe { GetProcAddress(hmod, PCSTR(135usize as *const u8)) } {
        let set_mode: SetPreferredAppModeFn = unsafe { core::mem::transmute(p135) };
        let _ = unsafe { set_mode(if is_dark { 2 } else { 3 }) };
    }
    if let Some(p136) = unsafe { GetProcAddress(hmod, PCSTR(136usize as *const u8)) } {
        let flush: FlushMenuThemesFn = unsafe { core::mem::transmute(p136) };
        unsafe { flush() };
    }
}

fn resolve_process_exe_path(hwnd: HWND) -> Option<String> {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    if pid == 0 {
        return None;
    }
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut buf = [0u16; 520];
    let mut len = buf.len() as u32;
    let ok = unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            windows::core::PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
    };
    unsafe {
        let _ = windows::Win32::Foundation::CloseHandle(handle);
    }
    ok.ok()?;
    if len == 0 {
        return None;
    }
    let path = String::from_utf16_lossy(&buf[..len as usize]);
    if std::path::Path::new(&path).is_file() {
        Some(path)
    } else {
        None
    }
}

fn shell_open(op: &str, file: &str, params: Option<&str>) {
    let op_w: Vec<u16> = op.encode_utf16().chain(core::iter::once(0)).collect();
    let file_w: Vec<u16> = file.encode_utf16().chain(core::iter::once(0)).collect();
    let params_w: Option<Vec<u16>> =
        params.map(|p| p.encode_utf16().chain(core::iter::once(0)).collect());
    unsafe {
        let _ = ShellExecuteW(
            None,
            PCWSTR(op_w.as_ptr()),
            PCWSTR(file_w.as_ptr()),
            params_w.as_ref().map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr())),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

fn lock_workstation() {
    type LockFn = unsafe extern "system" fn() -> BOOL;
    let user32: Vec<u16> = "user32.dll\0".encode_utf16().collect();
    let Ok(hmod) = (unsafe { GetModuleHandleW(PCWSTR(user32.as_ptr())) }) else {
        return;
    };
    let Some(proc_ptr) = (unsafe { GetProcAddress(hmod, windows::core::s!("LockWorkStation")) }) else {
        return;
    };
    let lock_fn: LockFn = unsafe { core::mem::transmute(proc_ptr) };
    let _ = unsafe { lock_fn() };
}
