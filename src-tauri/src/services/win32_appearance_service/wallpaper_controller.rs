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

/// Applies wallpaper (if non-empty) without broadcasting `WM_SETTINGCHANGE`.
pub fn apply_wallpaper_only(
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

    Ok(())
}

/// Applies wallpaper (if non-empty) and broadcasts `ImmersiveColorSet` + `WindowsThemeElement` across Windows.
pub fn apply_wallpaper_and_broadcast(
    wallpaper_path: &str,
    fit_style: WallpaperFitStyle,
) -> Result<(), WinThemeError> {
    apply_wallpaper_only(wallpaper_path, fit_style)?;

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

pub(super) fn is_taskbar_tray_class(class_name: &str) -> bool {
    matches!(class_name, "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
}

pub(super) fn push_unique_hwnd(list: &mut Vec<isize>, raw_hwnd: isize) {
    if raw_hwnd != 0 && !list.contains(&raw_hwnd) {
        list.push(raw_hwnd);
    }
}

#[cfg(windows)]
static BROADCAST_IN_FLIGHT: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

#[cfg(windows)]
static BROADCAST_PENDING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

#[cfg(windows)]
fn read_window_class_name(hwnd: windows::Win32::Foundation::HWND) -> Option<String> {
    use windows::Win32::UI::WindowsAndMessaging::GetClassNameW;

    let mut buf = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&buf[..len as usize]))
}

#[cfg(windows)]
fn is_taskbar_child_target_class(class_name: &str) -> bool {
    matches!(
        class_name,
        "DesktopWindowXamlSource" | "WorkerW" | "ReBarWindow32"
    )
}

#[cfg(windows)]
fn read_hkcu_dword(subkey_nul: &str, val_name_nul: &str) -> Option<u32> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
        REG_DWORD, REG_VALUE_TYPE,
    };

    let subkey: Vec<u16> = subkey_nul.encode_utf16().collect();
    let val_name: Vec<u16> = val_name_nul.encode_utf16().collect();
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

    let mut data = [0u8; 4];
    let mut size = data.len() as u32;
    let mut kind = REG_VALUE_TYPE::default();
    let q_err = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(val_name.as_ptr()),
            None,
            Some(&mut kind),
            Some(data.as_mut_ptr()),
            Some(&mut size),
        )
    };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    if q_err != ERROR_SUCCESS || size < 4 || kind != REG_DWORD {
        return None;
    }
    Some(u32::from_le_bytes(data))
}

#[cfg(windows)]
fn write_hkcu_dword(subkey_nul: &str, val_name_nul: &str, value: u32) -> bool {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE,
        REG_DWORD, REG_OPTION_NON_VOLATILE,
    };

    let subkey: Vec<u16> = subkey_nul.encode_utf16().collect();
    let val_name: Vec<u16> = val_name_nul.encode_utf16().collect();
    let mut hkey = HKEY::default();
    let open_err = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            0,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut hkey,
            None,
        )
    };
    if open_err != ERROR_SUCCESS {
        return false;
    }
    let set_err = unsafe {
        RegSetValueExW(
            hkey,
            PCWSTR(val_name.as_ptr()),
            0,
            REG_DWORD,
            Some(&value.to_le_bytes()),
        )
    };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    set_err == ERROR_SUCCESS
}

#[cfg(windows)]
fn read_is_system_dark_mode() -> bool {
    read_hkcu_dword(
        "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0",
        "SystemUsesLightTheme\0",
    )
    .map(|v| v == 0)
    .unwrap_or(true)
}

#[cfg(windows)]
fn collect_taskbars_by_find_window(class_name: &str, out: &mut Vec<isize>) {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::FindWindowExW;

    const MAX_TRAY_SEARCH_PER_CLASS: usize = 32;
    let class_w: Vec<u16> = class_name.encode_utf16().collect();
    let mut cursor = HWND::default();

    for _ in 0..MAX_TRAY_SEARCH_PER_CLASS {
        let Ok(hwnd) = (unsafe {
            FindWindowExW(
                HWND::default(),
                cursor,
                PCWSTR(class_w.as_ptr()),
                PCWSTR::null(),
            )
        }) else {
            break;
        };
        if hwnd.is_invalid() || hwnd.0.is_null() {
            break;
        }
        push_unique_hwnd(out, hwnd.0 as isize);
        cursor = hwnd;
    }
}

#[cfg(windows)]
fn collect_all_taskbar_hwnds() -> Vec<windows::Win32::Foundation::HWND> {
    use core::ffi::c_void;
    use windows::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::EnumWindows;

    let mut raw_hwnds: Vec<isize> = Vec::new();
    for class_name in ["Shell_TrayWnd\0", "Shell_SecondaryTrayWnd\0"] {
        collect_taskbars_by_find_window(class_name, &mut raw_hwnds);
    }

    unsafe extern "system" fn enum_top_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let Some(class_name) = read_window_class_name(hwnd) else {
            return BOOL(1);
        };
        if is_taskbar_tray_class(&class_name) {
            let list = unsafe { &mut *(lparam.0 as *mut Vec<isize>) };
            push_unique_hwnd(list, hwnd.0 as isize);
        }
        BOOL(1)
    }

    unsafe {
        let _ = EnumWindows(
            Some(enum_top_cb),
            LPARAM(&mut raw_hwnds as *mut Vec<isize> as isize),
        );
    }

    raw_hwnds
        .into_iter()
        .map(|raw| HWND(raw as *mut c_void))
        .collect()
}

#[cfg(windows)]
fn send_timeout_msg(
    hwnd: windows::Win32::Foundation::HWND,
    msg: u32,
    lparam: windows::Win32::Foundation::LPARAM,
    timeout_ms: u32,
) {
    use windows::Win32::Foundation::WPARAM;
    use windows::Win32::UI::WindowsAndMessaging::{SendMessageTimeoutW, SMTO_ABORTIFHUNG};

    unsafe {
        let _ = SendMessageTimeoutW(
            hwnd,
            msg,
            WPARAM(0),
            lparam,
            SMTO_ABORTIFHUNG,
            timeout_ms,
            None,
        );
    }
}

#[cfg(windows)]
struct ChildThemeRefreshCtx {
    immersive_lparam: windows::Win32::Foundation::LPARAM,
    policy_lparam: windows::Win32::Foundation::LPARAM,
}

#[cfg(windows)]
fn notify_taskbar_children(
    tray_hwnd: windows::Win32::Foundation::HWND,
    immersive_lparam: windows::Win32::Foundation::LPARAM,
    policy_lparam: windows::Win32::Foundation::LPARAM,
) {
    use windows::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{EnumChildWindows, WM_SETTINGCHANGE};

    unsafe extern "system" fn enum_child_cb(child: HWND, lparam: LPARAM) -> BOOL {
        let Some(class_name) = read_window_class_name(child) else {
            return BOOL(1);
        };
        if !is_taskbar_child_target_class(&class_name) {
            return BOOL(1);
        }
        let ctx = unsafe { &*(lparam.0 as *const ChildThemeRefreshCtx) };
        send_timeout_msg(child, WM_SETTINGCHANGE, ctx.immersive_lparam, 150);
        send_timeout_msg(child, WM_SETTINGCHANGE, ctx.policy_lparam, 150);
        BOOL(1)
    }

    let ctx = ChildThemeRefreshCtx {
        immersive_lparam,
        policy_lparam,
    };
    unsafe {
        let _ = EnumChildWindows(
            tray_hwnd,
            Some(enum_child_cb),
            LPARAM(&ctx as *const ChildThemeRefreshCtx as isize),
        );
    }
}

#[cfg(windows)]
fn notify_single_taskbar_window(
    tray_hwnd: windows::Win32::Foundation::HWND,
    dark_flag: u32,
    immersive_lparam: windows::Win32::Foundation::LPARAM,
    policy_lparam: windows::Win32::Foundation::LPARAM,
) {
    use windows::Win32::Foundation::LPARAM;
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
    use windows::Win32::UI::WindowsAndMessaging::{WM_SETTINGCHANGE, WM_THEMECHANGED};

    unsafe {
        let _ = DwmSetWindowAttribute(
            tray_hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&dark_flag as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        );
    }

    send_timeout_msg(tray_hwnd, WM_SETTINGCHANGE, immersive_lparam, 300);
    send_timeout_msg(tray_hwnd, WM_SETTINGCHANGE, policy_lparam, 300);
    send_timeout_msg(tray_hwnd, WM_THEMECHANGED, LPARAM(0), 200);
    notify_taskbar_children(tray_hwnd, immersive_lparam, policy_lparam);
}

#[cfg(windows)]
fn notify_all_taskbar_windows() {
    use windows::Win32::Foundation::LPARAM;

    let tray_hwnds = collect_all_taskbar_hwnds();
    if tray_hwnds.is_empty() {
        return;
    }

    let dark_flag = u32::from(read_is_system_dark_mode());
    let immersive: Vec<u16> = "ImmersiveColorSet\0".encode_utf16().collect();
    let policy: Vec<u16> = "WindowsThemeElement\0".encode_utf16().collect();
    let immersive_lparam = LPARAM(immersive.as_ptr() as isize);
    let policy_lparam = LPARAM(policy.as_ptr() as isize);

    for tray_hwnd in tray_hwnds {
        notify_single_taskbar_window(tray_hwnd, dark_flag, immersive_lparam, policy_lparam);
    }
}

#[cfg(windows)]
fn pulse_taskbar_acrylic_and_accent_registry() {
    use std::time::Duration;

    const PERSONALIZE_KEY: &str =
        "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0";
    const ACCENT_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Accent\0";
    const ENABLE_TRANSPARENCY: &str = "EnableTransparency\0";
    const ACCENT_COLOR_MENU: &str = "AccentColorMenu\0";

    let transp = read_hkcu_dword(PERSONALIZE_KEY, ENABLE_TRANSPARENCY);
    let accent_menu = read_hkcu_dword(ACCENT_KEY, ACCENT_COLOR_MENU);

    let toggled_transp = transp == Some(1);
    let toggled_accent = accent_menu.is_some();

    if !toggled_transp && !toggled_accent {
        return;
    }

    if toggled_transp {
        let _ = write_hkcu_dword(PERSONALIZE_KEY, ENABLE_TRANSPARENCY, 0);
    }
    if let Some(orig_accent) = accent_menu {
        let _ = write_hkcu_dword(ACCENT_KEY, ACCENT_COLOR_MENU, orig_accent ^ 1);
    }

    notify_all_taskbar_windows();
    std::thread::sleep(Duration::from_millis(45));

    if toggled_transp {
        let _ = write_hkcu_dword(PERSONALIZE_KEY, ENABLE_TRANSPARENCY, 1);
    }
    if let Some(orig_accent) = accent_menu {
        let _ = write_hkcu_dword(ACCENT_KEY, ACCENT_COLOR_MENU, orig_accent);
    }

    notify_all_taskbar_windows();
}

#[cfg(windows)]
fn broadcast_setting_change_to_all() {
    use windows::Win32::Foundation::LPARAM;
    use windows::Win32::UI::WindowsAndMessaging::{HWND_BROADCAST, WM_SETTINGCHANGE};

    let immersive_bg: Vec<u16> = "ImmersiveColorSet\0".encode_utf16().collect();
    let policy_bg: Vec<u16> = "WindowsThemeElement\0".encode_utf16().collect();
    send_timeout_msg(
        HWND_BROADCAST,
        WM_SETTINGCHANGE,
        LPARAM(immersive_bg.as_ptr() as isize),
        250,
    );
    send_timeout_msg(
        HWND_BROADCAST,
        WM_SETTINGCHANGE,
        LPARAM(policy_bg.as_ptr() as isize),
        250,
    );
}

#[cfg(windows)]
fn run_broadcast_worker_loop() {
    use std::sync::atomic::Ordering;
    use std::time::Duration;

    loop {
        while BROADCAST_PENDING.swap(false, Ordering::SeqCst) {
            pulse_taskbar_acrylic_and_accent_registry();
            broadcast_setting_change_to_all();
            std::thread::sleep(Duration::from_millis(150));
            notify_all_taskbar_windows();
        }
        BROADCAST_IN_FLIGHT.store(false, Ordering::SeqCst);
        if !BROADCAST_PENDING.load(Ordering::SeqCst) {
            break;
        }
        if BROADCAST_IN_FLIGHT
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            break;
        }
    }
}

#[cfg(windows)]
fn broadcast_theme_change_win32() {
    use std::sync::atomic::Ordering;

    notify_all_taskbar_windows();
    BROADCAST_PENDING.store(true, Ordering::SeqCst);

    if BROADCAST_IN_FLIGHT
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }

    // Run bounded broadcast off the caller thread so hung third-party apps cannot freeze WinTheme.
    std::thread::spawn(run_broadcast_worker_loop);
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
