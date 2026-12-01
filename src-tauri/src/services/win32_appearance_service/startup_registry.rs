use std::path::{Path, PathBuf};

use crate::domain::WinThemeError;

const STARTUP_RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const STARTUP_APPROVED_RUN_KEY: &str =
    "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run";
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

/// Extracts the target executable path from a `HKCU\...\Run` command value.
pub fn parse_executable_from_run_command(raw_cmd: &str) -> Option<PathBuf> {
    let trimmed = raw_cmd.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(after_quote) = trimmed.strip_prefix('"') {
        let end = after_quote.find('"')?;
        let exe = after_quote[..end].trim();
        return (!exe.is_empty()).then(|| PathBuf::from(exe));
    }
    let lower = trimmed.to_ascii_lowercase();
    if let Some(idx) = lower.find(".exe") {
        let end = idx + 4;
        let exe = trimmed[..end].trim();
        return (!exe.is_empty()).then(|| PathBuf::from(exe));
    }
    trimmed.split_whitespace().next().map(PathBuf::from)
}

/// Returns `true` when `path` points to a temporary Cargo dev build or system temp binary.
pub fn is_temp_or_dev_binary_path(path: &Path) -> bool {
    let normalized = path.to_string_lossy().to_ascii_lowercase().replace('/', "\\");
    normalized.contains("\\target\\debug\\")
        || normalized.contains("\\wt_target\\")
        || normalized.contains("\\appdata\\local\\temp\\")
}

/// Interprets Windows Task Manager `StartupApproved\Run` `REG_BINARY` bytes (even first byte = enabled).
pub fn is_startup_approved_bytes_enabled(bytes: &[u8]) -> bool {
    bytes.first().is_none_or(|b| (b & 1) == 0)
}

/// Prefers an installed production executable when running under dev/temp builds so `tauri dev`
/// does not hijack Windows Startup with a localhost-dependent debug binary.
pub fn resolve_preferred_startup_exe(current_exe: &Path, installed_candidates: &[PathBuf]) -> PathBuf {
    if cfg!(debug_assertions) || is_temp_or_dev_binary_path(current_exe) {
        if let Some(installed) = installed_candidates.iter().find(|p| p.is_file()) {
            return installed.clone();
        }
    }
    current_exe.to_path_buf()
}

fn default_installed_exe_candidates() -> Vec<PathBuf> {
    let program_files =
        std::env::var("ProgramFiles").unwrap_or_else(|_| "C:\\Program Files".to_string());
    let mut list = vec![PathBuf::from(program_files)
        .join("WinTheme")
        .join("wintheme.exe")];
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        if !local_app_data.trim().is_empty() {
            list.push(
                PathBuf::from(local_app_data)
                    .join("Programs")
                    .join("WinTheme")
                    .join("wintheme.exe"),
            );
        }
    }
    list
}

/// Checks whether `WinTheme` is currently registered and approved under Windows startup Run keys.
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

/// Registers or removes `WinTheme` across `HKCU\...\Run` and `StartupApproved\Run`.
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

/// Self-heals stale/dev startup paths on launch while respecting explicit Task Manager disables.
pub fn reconcile_windows_startup(desired_enabled: bool, start_minimized: bool) -> bool {
    #[cfg(windows)]
    {
        reconcile_startup_win32(desired_enabled, start_minimized)
    }
    #[cfg(not(windows))]
    {
        let _ = start_minimized;
        desired_enabled
    }
}

#[cfg(windows)]
fn reconcile_startup_win32(desired_enabled: bool, start_minimized: bool) -> bool {
    let raw_run = read_raw_run_command_win32();
    if raw_run.is_some() && !read_startup_approved_win32() {
        return false;
    }
    if desired_enabled {
        let _ = sync_startup_win32(true, start_minimized);
        return read_startup_win32();
    }
    if let Some(raw) = raw_run {
        let broken = parse_executable_from_run_command(&raw)
            .is_none_or(|p| is_temp_or_dev_binary_path(&p) || !p.is_file());
        if broken {
            let _ = sync_startup_win32(false, start_minimized);
            return false;
        }
        if read_startup_win32() {
            let _ = sync_startup_win32(true, start_minimized);
            return true;
        }
    }
    false
}

#[cfg(windows)]
fn read_raw_run_command_win32() -> Option<String> {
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
        return None;
    }
    let mut buf = [0u16; 1024];
    let mut bytes = (buf.len() * 2) as u32;
    let q_err = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(val_name.as_ptr()),
            None,
            None,
            Some(buf.as_mut_ptr().cast::<u8>()),
            Some(&mut bytes),
        )
    };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    if q_err != ERROR_SUCCESS || bytes < 2 {
        return None;
    }
    let u16_len = ((bytes as usize) / 2).min(buf.len());
    let text = String::from_utf16_lossy(&buf[..u16_len]);
    let trimmed = text.trim_end_matches('\0').trim().to_string();
    (!trimmed.is_empty()).then_some(trimmed)
}

#[cfg(windows)]
fn read_startup_approved_win32() -> bool {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
    };

    let subkey: Vec<u16> = STARTUP_APPROVED_RUN_KEY
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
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
        return true;
    }
    let mut buf = [0u8; 64];
    let mut bytes = buf.len() as u32;
    let q_err = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(val_name.as_ptr()),
            None,
            None,
            Some(buf.as_mut_ptr()),
            Some(&mut bytes),
        )
    };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    if q_err != ERROR_SUCCESS || bytes == 0 {
        return true;
    }
    is_startup_approved_bytes_enabled(&buf[..(bytes as usize).min(buf.len())])
}

#[cfg(windows)]
fn sync_startup_approved_win32(enabled: bool) {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_WRITE, REG_BINARY, REG_OPTION_NON_VOLATILE,
    };

    let subkey: Vec<u16> = STARTUP_APPROVED_RUN_KEY
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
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
        return;
    }
    if enabled {
        let approved_bytes: [u8; 12] = [2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        unsafe {
            let _ = RegSetValueExW(
                hkey,
                PCWSTR(val_name.as_ptr()),
                0,
                REG_BINARY,
                Some(&approved_bytes),
            );
        }
    } else {
        unsafe {
            let _ = RegDeleteValueW(hkey, PCWSTR(val_name.as_ptr()));
        }
    }
    unsafe {
        let _ = RegCloseKey(hkey);
    }
}

#[cfg(windows)]
fn read_startup_win32() -> bool {
    let Some(raw) = read_raw_run_command_win32() else {
        return false;
    };
    let Some(exe) = parse_executable_from_run_command(&raw) else {
        return false;
    };
    exe.is_file() && read_startup_approved_win32()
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
        let current_exe = std::env::current_exe().map_err(WinThemeError::Io)?;
        let target_exe = resolve_preferred_startup_exe(&current_exe, &default_installed_exe_candidates());
        let cmd = build_startup_command_value(&target_exe, start_minimized);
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
            sync_startup_approved_win32(true);
            Ok(())
        }
    } else {
        let del_err = unsafe { RegDeleteValueW(hkey, PCWSTR(val_name.as_ptr())) };
        sync_startup_approved_win32(false);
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
