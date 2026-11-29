use std::path::Path;

use crate::domain::WinThemeError;

const STARTUP_RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const STARTUP_VALUE_NAME: &str = "WinTheme";

/// Formats the quoted executable command line written into `HKCU\...\Run`.
pub fn build_startup_command_value(exe_path: &Path, start_minimized: bool) -> String {
    let clean = exe_path.to_string_lossy();
    if start_minimized {
        format!("\"{clean}\" --minimized")
    } else {
        format!("\"{clean}\"")
    }
}

/// Checks whether `WinTheme` is currently registered under Windows startup Run registry key.
pub fn read_windows_startup_enabled() -> bool {
    #[cfg(windows)]
    {
        read_startup_win32()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Registers or removes `WinTheme` in `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
pub fn sync_windows_startup_registry(
    enabled: bool,
    start_minimized: bool,
) -> Result<(), WinThemeError> {
    #[cfg(windows)]
    {
        sync_startup_win32(enabled, start_minimized)
    }
    #[cfg(not(windows))]
    {
        let _ = (enabled, start_minimized);
        Ok(())
    }
}

#[cfg(windows)]
fn read_startup_win32() -> bool {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
    };

    let subkey: Vec<u16> = STARTUP_RUN_KEY.encode_utf16().chain(std::iter::once(0)).collect();
    let val_name: Vec<u16> = STARTUP_VALUE_NAME
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut hkey = HKEY::default();
    let err = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_READ,
            &mut hkey,
        )
    };
    if err != ERROR_SUCCESS {
        return false;
    }
    let mut size = 0u32;
    let q_err = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(val_name.as_ptr()),
            None,
            None,
            None,
            Some(&mut size),
        )
    };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    q_err == ERROR_SUCCESS && size > 2
}

#[cfg(windows)]
fn sync_startup_win32(enabled: bool, start_minimized: bool) -> Result<(), WinThemeError> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ,
    };

    let subkey: Vec<u16> = STARTUP_RUN_KEY.encode_utf16().chain(std::iter::once(0)).collect();
    let val_name: Vec<u16> = STARTUP_VALUE_NAME
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut hkey = HKEY::default();
    let err = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        )
    };
    if err != ERROR_SUCCESS {
        return Err(WinThemeError::Win32(format!(
            "failed opening startup Run key: {}",
            err.0
        )));
    }

    let result = if enabled {
        let exe_path = std::env::current_exe().map_err(WinThemeError::Io)?;
        let cmd = build_startup_command_value(&exe_path, start_minimized);
        let wide_cmd: Vec<u16> = cmd.encode_utf16().chain(std::iter::once(0)).collect();
        let bytes = unsafe {
            std::slice::from_raw_parts(wide_cmd.as_ptr() as *const u8, wide_cmd.len() * 2)
        };
        let set_err = unsafe {
            RegSetValueExW(hkey, PCWSTR(val_name.as_ptr()), 0, REG_SZ, Some(bytes))
        };
        if set_err != ERROR_SUCCESS {
            Err(WinThemeError::Win32(format!(
                "RegSetValueExW startup failed: {}",
                set_err.0
            )))
        } else {
            Ok(())
        }
    } else {
        let del_err = unsafe { RegDeleteValueW(hkey, PCWSTR(val_name.as_ptr())) };
        if del_err != ERROR_SUCCESS && del_err != ERROR_FILE_NOT_FOUND {
            Err(WinThemeError::Win32(format!(
                "RegDeleteValueW startup failed: {}",
                del_err.0
            )))
        } else {
            Ok(())
        }
    };

    unsafe {
        let _ = RegCloseKey(hkey);
    }
    result
}
