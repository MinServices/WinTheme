use std::path::Path;

use crate::domain::theme_models::WallpaperFitStyle;
use crate::domain::WinThemeError;
use crate::services::system_theme_service::validate_safe_file_path;

/// Native file dialog filter preset.
#[derive(Debug, Clone, Copy)]
pub enum DialogFilterKind {
    Images,
    ThemeFiles,
    Executables,
}

/// Reads the currently active Windows desktop wallpaper path via `SystemParametersInfoW`.
pub fn read_current_wallpaper_path() -> String {
    #[cfg(windows)]
    {
        read_wallpaper_win32().unwrap_or_default()
    }
    #[cfg(not(windows))]
    {
        String::new()
    }
}

/// Broadcasts `ImmersiveColorSet` and `WindowsThemeElement` to Explorer Taskbar and top-level windows.
pub fn broadcast_theme_change() {
    #[cfg(windows)]
    broadcast_theme_change_win32();
}

/// Applies wallpaper (if non-empty) and broadcasts `ImmersiveColorSet` + `WindowsThemeElement` across Windows.
pub fn apply_wallpaper_and_broadcast(
    wallpaper_path: &str,
    fit_style: WallpaperFitStyle,
) -> Result<(), WinThemeError> {
    let trimmed = wallpaper_path.trim();
    if !trimmed.is_empty() {
        let safe = validate_safe_file_path(Path::new(trimmed))?;
        if !safe.exists() {
            return Err(WinThemeError::NotFound(format!(
                "wallpaper file missing: {}",
                safe.display()
            )));
        }
        #[cfg(windows)]
        {
            write_wallpaper_style_win32(fit_style)?;
            set_wallpaper_win32(&safe)?;
        }
    } else {
        let _ = fit_style;
    }

    #[cfg(windows)]
    broadcast_theme_change_win32();

    Ok(())
}

/// Launches a `.theme` file through Windows Shell handler (`ShellExecuteW`) for full `.msstyles`/sound packs.
pub fn launch_native_theme_file(theme_path: &str) -> Result<(), WinThemeError> {
    let safe = validate_safe_file_path(Path::new(theme_path.trim()))?;
    if !safe.exists() {
        return Err(WinThemeError::NotFound(format!(
            "theme file not found: {}",
            safe.display()
        )));
    }
    #[cfg(windows)]
    {
        shell_open_theme_win32(&safe)?;
    }
    Ok(())
}

/// Opens a native Win32 file picker dialog on Windows (`GetOpenFileNameW`).
pub fn pick_file_with_dialog(kind: DialogFilterKind) -> Option<String> {
    #[cfg(windows)]
    {
        pick_file_win32(kind)
    }
    #[cfg(not(windows))]
    {
        let _ = kind;
        None
    }
}

#[cfg(windows)]
fn read_wallpaper_win32() -> Option<String> {
    use core::ffi::c_void;
    use windows::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETDESKWALLPAPER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };

    let mut buf = [0u16; 520];
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            buf.len() as u32,
            Some(buf.as_mut_ptr() as *mut c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    if ok.is_err() {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let text = String::from_utf16_lossy(&buf[..len]).trim().to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

#[cfg(windows)]
fn write_wallpaper_style_win32(style: WallpaperFitStyle) -> Result<(), WinThemeError> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_WRITE,
        REG_OPTION_NON_VOLATILE, REG_SZ,
    };

    let (style_str, tile_str) = style.to_registry_pair();
    let subkey: Vec<u16> = "Control Panel\\Desktop\0".encode_utf16().collect();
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
            "open Control Panel\\Desktop failed: {}",
            err.0
        )));
    }

    let write_sz = |name: &str, val: &str| {
        let w_name: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        let w_val: Vec<u16> = val.encode_utf16().chain(std::iter::once(0)).collect();
        let byte_slice =
            unsafe { std::slice::from_raw_parts(w_val.as_ptr() as *const u8, w_val.len() * 2) };
        unsafe { RegSetValueExW(hkey, PCWSTR(w_name.as_ptr()), 0, REG_SZ, Some(byte_slice)) }
    };

    let e1 = write_sz("WallpaperStyle", style_str);
    let e2 = write_sz("TileWallpaper", tile_str);
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    if e1 != ERROR_SUCCESS || e2 != ERROR_SUCCESS {
        return Err(WinThemeError::Win32(
            "failed updating WallpaperStyle in Registry".to_string(),
        ));
    }
    Ok(())
}

#[cfg(windows)]
fn set_wallpaper_win32(path: &Path) -> Result<(), WinThemeError> {
    use core::ffi::c_void;
    use windows::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SPI_SETDESKWALLPAPER,
    };

    let mut wide: Vec<u16> = path
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        SystemParametersInfoW(
            SPI_SETDESKWALLPAPER,
            0,
            Some(wide.as_mut_ptr() as *mut c_void),
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        )
    }
    .map_err(|e| WinThemeError::Win32(format!("SPI_SETDESKWALLPAPER failed: {e}")))
}

#[cfg(windows)]
static BROADCAST_IN_FLIGHT: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

#[cfg(windows)]
fn notify_tray_window_class(class_name: &str, lparam: windows::Win32::Foundation::LPARAM) {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::WPARAM;
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, SendMessageTimeoutW, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE,
    };

    let class_w: Vec<u16> = class_name.encode_utf16().collect();
    let Ok(tray_hwnd) = (unsafe { FindWindowW(PCWSTR(class_w.as_ptr()), PCWSTR::null()) }) else {
        return;
    };
    if tray_hwnd.is_invalid() {
        return;
    }
    unsafe {
        let _ = SendMessageTimeoutW(
            tray_hwnd,
            WM_SETTINGCHANGE,
            WPARAM(0),
            lparam,
            SMTO_ABORTIFHUNG,
            300,
            None,
        );
    }
}

#[cfg(windows)]
fn broadcast_theme_change_win32() {
    use std::sync::atomic::Ordering;
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        SendMessageTimeoutW, SendNotifyMessageW, HWND_BROADCAST, SMTO_ABORTIFHUNG,
        WM_SETTINGCHANGE,
    };

    let immersive: Vec<u16> = "ImmersiveColorSet\0".encode_utf16().collect();
    let immersive_lparam = LPARAM(immersive.as_ptr() as isize);

    for class_name in ["Shell_TrayWnd\0", "Shell_SecondaryTrayWnd\0"] {
        notify_tray_window_class(class_name, immersive_lparam);
    }

    unsafe {
        let _ = SendNotifyMessageW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), immersive_lparam);
    }

    if BROADCAST_IN_FLIGHT
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }

    // Run bounded broadcast off the caller thread so hung third-party apps cannot freeze WinTheme.
    std::thread::spawn(move || {
        let immersive_bg: Vec<u16> = "ImmersiveColorSet\0".encode_utf16().collect();
        let policy_bg: Vec<u16> = "WindowsThemeElement\0".encode_utf16().collect();
        let l_imm = LPARAM(immersive_bg.as_ptr() as isize);
        let l_pol = LPARAM(policy_bg.as_ptr() as isize);
        unsafe {
            let _ = SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                WPARAM(0),
                l_imm,
                SMTO_ABORTIFHUNG,
                250,
                None,
            );
            let _ = SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                WPARAM(0),
                l_pol,
                SMTO_ABORTIFHUNG,
                250,
                None,
            );
        }
        BROADCAST_IN_FLIGHT.store(false, Ordering::SeqCst);
    });
}

#[cfg(windows)]
fn shell_open_theme_win32(path: &Path) -> Result<(), WinThemeError> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let _ = path;
    let op: Vec<u16> = "open\0".encode_utf16().collect();
    let target_w: Vec<u16> = "ms-settings:personalization-themes\0".encode_utf16().collect();

    let hinst = unsafe {
        ShellExecuteW(
            HWND::default(),
            PCWSTR(op.as_ptr()),
            PCWSTR(target_w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if (hinst.0 as isize) <= 32 {
        return Err(WinThemeError::Win32(format!(
            "ShellExecuteW failed with code {}",
            hinst.0 as isize
        )));
    }
    Ok(())
}

#[cfg(windows)]
fn pick_file_win32(kind: DialogFilterKind) -> Option<String> {
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };

    let filter_str = match kind {
        DialogFilterKind::Images => "Wallpaper Media (*.png;*.jpg;*.jpeg;*.webp;*.bmp;*.gif;*.mp4;*.webm;*.mov;*.mkv)\0*.png;*.jpg;*.jpeg;*.webp;*.bmp;*.gif;*.mp4;*.webm;*.mov;*.mkv\0Images & GIF (*.png;*.jpg;*.jpeg;*.webp;*.bmp;*.gif)\0*.png;*.jpg;*.jpeg;*.webp;*.bmp;*.gif\0Videos (*.mp4;*.webm;*.mov;*.mkv)\0*.mp4;*.webm;*.mov;*.mkv\0All Files\0*.*\0\0",
        DialogFilterKind::ThemeFiles => "Windows Theme Files\0*.theme\0All Files\0*.*\0\0",
        DialogFilterKind::Executables => "Windows Executables (*.exe)\0*.exe\0All Files\0*.*\0\0",
    };
    let filter_w: Vec<u16> = filter_str.encode_utf16().collect();
    let mut file_buf = [0u16; 1024];

    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        lpstrFilter: PCWSTR(filter_w.as_ptr()),
        lpstrFile: PWSTR(file_buf.as_mut_ptr()),
        nMaxFile: file_buf.len() as u32,
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };

    let ok = unsafe { GetOpenFileNameW(&mut ofn) };
    if !ok.as_bool() {
        return None;
    }
    let len = file_buf
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(file_buf.len());
    let chosen = String::from_utf16_lossy(&file_buf[..len]).trim().to_string();
    if chosen.is_empty() {
        None
    } else {
        Some(chosen)
    }
}
