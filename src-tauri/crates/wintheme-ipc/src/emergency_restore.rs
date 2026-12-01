use crate::shm_contract::{SHELL_UNDO_WINDOW_MSG, TASKBAR_CREATED_MSG};

/// Immediately restores hidden Windows Taskbars, secondary taskbar policy, work area, and unhooks Chrome windows.
pub fn perform_emergency_shell_restore() {
    #[cfg(windows)]
    win_impl::perform_restore_win32(true);
}

/// Restores Windows Taskbars, secondary taskbar policy, and desktop work area without detaching active Chrome hooks.
pub fn perform_taskbar_and_workarea_restore_only() {
    #[cfg(windows)]
    win_impl::perform_restore_win32(false);
}

/// Dispatches the `"WinThemeChromeUndo"` message to all top-level windows using bounded timeouts.
pub fn broadcast_chrome_undo_nonblocking() {
    #[cfg(windows)]
    win_impl::broadcast_registered_message(SHELL_UNDO_WINDOW_MSG);
}

/// Dispatches `TaskbarCreated` so running apps re-register tray icons cleanly.
pub fn broadcast_taskbar_created_nonblocking() {
    #[cfg(windows)]
    win_impl::broadcast_registered_message(TASKBAR_CREATED_MSG);
}

#[cfg(windows)]
mod win_impl {
    use core::ffi::c_void;

    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{BOOL, HWND, LPARAM, RECT, WPARAM};
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE,
        REG_DWORD, REG_OPTION_NON_VOLATILE,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, FindWindowExW, GetClassNameW, GetWindowRect, IsWindowVisible,
        RegisterWindowMessageW, SendMessageTimeoutW, ShowWindowAsync, SystemParametersInfoW,
        HWND_BROADCAST, SMTO_ABORTIFHUNG, SPIF_SENDCHANGE, SPI_SETWORKAREA, SW_SHOWNA,
        SW_SHOWNOACTIVATE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WM_SETTINGCHANGE,
    };

    use super::{broadcast_chrome_undo_nonblocking, broadcast_taskbar_created_nonblocking};

    pub fn perform_restore_win32(include_chrome_undo: bool) {
        restore_taskbar_windows();
        restore_multimonitor_taskbar_registry();
        restore_primary_work_area();
        if include_chrome_undo {
            broadcast_chrome_undo_nonblocking();
        }
        broadcast_taskbar_created_nonblocking();
    }

    pub fn restore_taskbar_windows() {
        unsafe extern "system" fn enum_proc(hwnd: HWND, _lparam: LPARAM) -> BOOL {
            let mut cls = [0u16; 64];
            let len = unsafe { GetClassNameW(hwnd, &mut cls) };
            if len <= 0 {
                return BOOL(1);
            }
            let name = String::from_utf16_lossy(&cls[..len as usize]);
            if (name == "Shell_TrayWnd" || name == "Shell_SecondaryTrayWnd")
                && !unsafe { IsWindowVisible(hwnd) }.as_bool()
            {
                let _ = unsafe { ShowWindowAsync(hwnd, SW_SHOWNOACTIVATE) };
                let _ = unsafe { ShowWindowAsync(hwnd, SW_SHOWNA) };
            }
            BOOL(1)
        }

        let _ = unsafe { EnumWindows(Some(enum_proc), LPARAM(0)) };
    }

    fn restore_multimonitor_taskbar_registry() {
        let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced\0"
            .encode_utf16()
            .collect();
        let val_name: Vec<u16> = "MMTaskbarEnabled\0".encode_utf16().collect();
        let mut hkey = HKEY::default();
        let open_res = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                0,
                None,
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                None,
                &mut hkey,
                None,
            )
        };
        if open_res.0 == 0 {
            let one: u32 = 1;
            unsafe {
                let _ = RegSetValueExW(
                    hkey,
                    PCWSTR(val_name.as_ptr()),
                    0,
                    REG_DWORD,
                    Some(&one.to_le_bytes()),
                );
                let _ = RegCloseKey(hkey);
            }
        }
        let topic: Vec<u16> = "TraySettings\0".encode_utf16().collect();
        let _ = unsafe {
            SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                WPARAM(0),
                LPARAM(topic.as_ptr() as isize),
                SMTO_ABORTIFHUNG,
                150,
                None,
            )
        };
    }

    fn restore_primary_work_area() {
        use windows::Win32::Foundation::POINT;
        use windows::Win32::Graphics::Gdi::{
            GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
        };
        let mon = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
        let mut mi = MONITORINFO {
            cbSize: core::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !unsafe { GetMonitorInfoW(mon, &mut mi) }.as_bool() {
            return;
        }
        let mut work = mi.rcMonitor;
        let tray_cls: Vec<u16> = "Shell_TrayWnd\0".encode_utf16().collect();
        let mut cursor = HWND::default();
        while let Ok(tray_hwnd) =
            unsafe { FindWindowExW(None, cursor, PCWSTR(tray_cls.as_ptr()), PCWSTR::null()) }
        {
            if tray_hwnd.0.is_null() {
                break;
            }
            cursor = tray_hwnd;
            let mut tr = RECT::default();
            if unsafe { GetWindowRect(tray_hwnd, &mut tr) }.is_err() {
                continue;
            }
            let tw = tr.right - tr.left;
            let th = tr.bottom - tr.top;
            if tw <= 0 || th <= 0 {
                continue;
            }
            let mw = work.right - work.left;
            let mh = work.bottom - work.top;
            if tw >= mw / 2 && tr.top >= work.bottom - th - 4 && th < mh / 3 {
                work.bottom = tr.top;
                break;
            } else if tw >= mw / 2 && tr.bottom <= work.top + th + 4 && th < mh / 3 {
                work.top = tr.bottom;
                break;
            } else if th >= mh / 2 && tr.left >= work.right - tw - 4 && tw < mw / 3 {
                work.right = tr.left;
                break;
            } else if th >= mh / 2 && tr.right <= work.left + tw + 4 && tw < mw / 3 {
                work.left = tr.right;
                break;
            }
        }
        let _ = unsafe {
            SystemParametersInfoW(
                SPI_SETWORKAREA,
                0,
                Some((&mut work as *mut RECT).cast::<c_void>()),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(SPIF_SENDCHANGE.0),
            )
        };
    }

    pub fn broadcast_registered_message(msg_name: &str) {
        let wide: Vec<u16> = msg_name.encode_utf16().chain(std::iter::once(0)).collect();
        let msg_id = unsafe { RegisterWindowMessageW(PCWSTR(wide.as_ptr())) };
        if msg_id == 0 {
            return;
        }
        let _ = unsafe {
            SendMessageTimeoutW(
                HWND_BROADCAST,
                msg_id,
                WPARAM(0),
                LPARAM(0),
                SMTO_ABORTIFHUNG,
                150,
                None,
            )
        };
    }
}
