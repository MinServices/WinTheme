use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use windows::core::PCWSTR;
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, WPARAM};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegGetValueW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_SET_VALUE, REG_DWORD, REG_OPTION_NON_VOLATILE, RRF_RT_REG_DWORD,
};
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Shell::{SHAppBarMessage, ABM_GETSTATE, ABM_SETSTATE, ABS_AUTOHIDE, APPBARDATA};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetWindowThreadProcessId, IsWindow, IsWindowVisible,
    SendMessageTimeoutW, ShowWindowAsync, HWND_BROADCAST, SMTO_ABORTIFHUNG, SW_HIDE, SW_SHOWNA,
    SW_SHOWNOACTIVATE, WM_SETTINGCHANGE,
};

static HIDE_ACTIVE: AtomicBool = AtomicBool::new(false);

fn hidden_hwnds() -> &'static Mutex<Vec<isize>> {
    static LIST: OnceLock<Mutex<Vec<isize>>> = OnceLock::new();
    LIST.get_or_init(|| Mutex::new(Vec::new()))
}

fn saved_mm_taskbar() -> &'static Mutex<Option<u32>> {
    static VAL: OnceLock<Mutex<Option<u32>>> = OnceLock::new();
    VAL.get_or_init(|| Mutex::new(None))
}

fn saved_autohide() -> &'static Mutex<Option<bool>> {
    static VAL: OnceLock<Mutex<Option<bool>>> = OnceLock::new();
    VAL.get_or_init(|| Mutex::new(None))
}

/// Manages hiding Explorer's Taskbar asynchronously while active and guaranteed restore on Drop.
pub struct TaskbarHideGuard {
    _event_hook: Option<HWINEVENTHOOK>,
}

impl TaskbarHideGuard {
    pub fn engage() -> Self {
        HIDE_ACTIVE.store(true, Ordering::SeqCst);
        backup_and_disable_secondary_taskbars();
        backup_and_disable_autohide();
        hide_explorer_taskbars_async();
        let hook = install_taskbar_show_hook();
        Self { _event_hook: hook }
    }

    pub fn enforce_tick(&self) {
        if HIDE_ACTIVE.load(Ordering::SeqCst) {
            hide_explorer_taskbars_async();
        }
    }
}

impl Drop for TaskbarHideGuard {
    fn drop(&mut self) {
        HIDE_ACTIVE.store(false, Ordering::SeqCst);
        if let Some(hook) = self._event_hook.take() {
            unsafe {
                let _ = UnhookWinEvent(hook);
            }
        }
        restore_autohide_if_needed();
        restore_secondary_taskbars_if_needed();
        show_explorer_taskbars_async();
    }
}

pub fn hide_explorer_taskbars_async() {
    let self_pid = std::process::id();
    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let self_pid = lparam.0 as u32;
        if is_explorer_taskbar(hwnd, self_pid) {
            if unsafe { IsWindowVisible(hwnd) }.as_bool() {
                let _ = unsafe { ShowWindowAsync(hwnd, SW_HIDE) };
            }
            if let Ok(mut list) = hidden_hwnds().lock() {
                let val = hwnd.0 as isize;
                if !list.contains(&val) {
                    list.push(val);
                }
            }
        }
        BOOL(1)
    }
    let _ = unsafe { EnumWindows(Some(enum_proc), LPARAM(self_pid as isize)) };
}

fn show_explorer_taskbars_async() {
    if let Ok(mut list) = hidden_hwnds().lock() {
        for raw in list.drain(..) {
            let hwnd = HWND(raw as *mut core::ffi::c_void);
            if unsafe { IsWindow(hwnd) }.as_bool() {
                let _ = unsafe { ShowWindowAsync(hwnd, SW_SHOWNOACTIVATE) };
                let _ = unsafe { ShowWindowAsync(hwnd, SW_SHOWNA) };
            }
        }
    }
    wintheme_ipc::emergency_restore::perform_emergency_shell_restore();
}

fn is_explorer_taskbar(hwnd: HWND, self_pid: u32) -> bool {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    if pid == 0 || pid == self_pid {
        return false;
    }
    let mut cls = [0u16; 64];
    let len = unsafe { GetClassNameW(hwnd, &mut cls) };
    if len <= 0 {
        return false;
    }
    let name = String::from_utf16_lossy(&cls[..len as usize]);
    name == "Shell_TrayWnd" || name == "Shell_SecondaryTrayWnd"
}

fn install_taskbar_show_hook() -> Option<HWINEVENTHOOK> {
    const EVENT_OBJECT_SHOW: u32 = 0x8002;
    const WINEVENT_OUTOFCONTEXT: u32 = 0x0000;

    let hook = unsafe {
        SetWinEventHook(
            EVENT_OBJECT_SHOW,
            EVENT_OBJECT_SHOW,
            None,
            Some(on_taskbar_show_event),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        )
    };
    if hook.is_invalid() {
        None
    } else {
        Some(hook)
    }
}

unsafe extern "system" fn on_taskbar_show_event(
    _hook: HWINEVENTHOOK,
    _event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if !HIDE_ACTIVE.load(Ordering::SeqCst) || id_object != 0 || id_child != 0 || hwnd.0.is_null() {
        return;
    }
    if is_explorer_taskbar(hwnd, std::process::id()) {
        let _ = unsafe { ShowWindowAsync(hwnd, SW_HIDE) };
    }
}

fn backup_and_disable_secondary_taskbars() {
    let subkey = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced\0"
        .encode_utf16()
        .collect::<Vec<u16>>();
    let val_name = "MMTaskbarEnabled\0".encode_utf16().collect::<Vec<u16>>();

    let mut existing = 1u32;
    let mut cb = core::mem::size_of::<u32>() as u32;
    let got = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            PCWSTR(val_name.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut existing as *mut u32).cast::<core::ffi::c_void>()),
            Some(&mut cb),
        )
    };
    if let Ok(mut slot) = saved_mm_taskbar().lock() {
        if slot.is_none() {
            *slot = Some(if got.0 == 0 { existing } else { 1 });
        }
    }
    write_mm_taskbar_dword(0);
}

fn restore_secondary_taskbars_if_needed() {
    if let Ok(mut slot) = saved_mm_taskbar().lock() {
        if let Some(prev) = slot.take() {
            write_mm_taskbar_dword(prev);
        }
    }
}

fn write_mm_taskbar_dword(val: u32) {
    let subkey = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced\0"
        .encode_utf16()
        .collect::<Vec<u16>>();
    let val_name = "MMTaskbarEnabled\0".encode_utf16().collect::<Vec<u16>>();
    let mut hkey = HKEY::default();
    let res = unsafe {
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
    if res.0 == 0 {
        unsafe {
            let _ = RegSetValueExW(
                hkey,
                PCWSTR(val_name.as_ptr()),
                0,
                REG_DWORD,
                Some(&val.to_le_bytes()),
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

fn backup_and_disable_autohide() {
    let mut abd = APPBARDATA {
        cbSize: core::mem::size_of::<APPBARDATA>() as u32,
        ..Default::default()
    };
    let state = unsafe { SHAppBarMessage(ABM_GETSTATE, &mut abd) };
    let is_autohide = (state & ABS_AUTOHIDE as usize) != 0;
    if let Ok(mut slot) = saved_autohide().lock() {
        if slot.is_none() {
            *slot = Some(is_autohide);
        }
    }
    if is_autohide {
        abd.lParam = LPARAM(0);
        unsafe {
            let _ = SHAppBarMessage(ABM_SETSTATE, &mut abd);
        }
    }
}

fn restore_autohide_if_needed() {
    if let Ok(mut slot) = saved_autohide().lock() {
        if let Some(was_autohide) = slot.take() {
            if was_autohide {
                let mut abd = APPBARDATA {
                    cbSize: core::mem::size_of::<APPBARDATA>() as u32,
                    lParam: LPARAM(ABS_AUTOHIDE as isize),
                    ..Default::default()
                };
                unsafe {
                    let _ = SHAppBarMessage(ABM_SETSTATE, &mut abd);
                }
            }
        }
    }
}
