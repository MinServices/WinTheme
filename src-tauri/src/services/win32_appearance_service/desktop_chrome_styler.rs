use std::sync::atomic::{AtomicBool, Ordering};

use crate::domain::settings_models::UiSurfaceStyle;
use crate::domain::theme_models::ThemeMode;
use crate::domain::WinThemeError;

use super::registry_personalize::parse_hex_rgb;

const WIN11_BUILD_MIN: u32 = 22_000;
const WIN11_22H2_ACRYLIC_BUILD_MIN: u32 = 22_523;
const DWMWA_COLOR_DEFAULT_VALUE: u32 = 0xFFFF_FFFF;

static CHROME_SYNC_ACTIVE: AtomicBool = AtomicBool::new(false);

/// Hardware-safe DWM & web blur strategy produced by anti-freeze evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SafeGlassDecision {
    pub effective_surface: UiSurfaceStyle,
    pub lightweight_web_blur: bool,
}

/// Evaluates whether the requested surface can run without drag/GPU freezes on this OS build.
pub fn resolve_safe_glass_strategy(
    requested: UiSurfaceStyle,
    os_build: u32,
    dwm_enabled: bool,
    anti_freeze_guard: bool,
    live_video_or_battery: bool,
) -> SafeGlassDecision {
    if matches!(requested, UiSurfaceStyle::Solid) {
        return SafeGlassDecision {
            effective_surface: UiSurfaceStyle::Solid,
            lightweight_web_blur: false,
        };
    }

    if anti_freeze_guard && !dwm_enabled {
        return SafeGlassDecision {
            effective_surface: UiSurfaceStyle::Solid,
            lightweight_web_blur: true,
        };
    }

    if anti_freeze_guard
        && matches!(requested, UiSurfaceStyle::LiquidGlass)
        && os_build > 0
        && os_build < WIN11_22H2_ACRYLIC_BUILD_MIN
    {
        // Legacy SetWindowCompositionAttribute acrylic freezes on drag/resize below build 22523.
        let stepped = if os_build >= WIN11_BUILD_MIN {
            UiSurfaceStyle::Mica
        } else {
            UiSurfaceStyle::Solid
        };
        return SafeGlassDecision {
            effective_surface: stepped,
            lightweight_web_blur: true,
        };
    }

    SafeGlassDecision {
        effective_surface: requested,
        lightweight_web_blur: anti_freeze_guard && live_video_or_battery,
    }
}

/// Converts `#RRGGBB` into Win32 COLORREF (`0x00BBGGRR`) for `DWMWA_BORDER_COLOR`.
pub fn hex_to_colorref_bgr(hex: &str) -> Result<u32, WinThemeError> {
    let (r, g, b) = parse_hex_rgb(hex)?;
    Ok(((b as u32) << 16) | ((g as u32) << 8) | (r as u32))
}

/// Queries whether Desktop Window Manager composition is active.
pub fn is_dwm_composition_enabled() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::Graphics::Dwm::DwmIsCompositionEnabled;
        unsafe { DwmIsCompositionEnabled() }
            .map(|res| res.as_bool())
            .unwrap_or(true)
    }
    #[cfg(not(windows))]
    {
        true
    }
}

/// Reads the current Windows build number from `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion`.
pub fn read_windows_build_number() -> u32 {
    #[cfg(windows)]
    {
        read_build_from_hklm().unwrap_or(WIN11_22H2_ACRYLIC_BUILD_MIN)
    }
    #[cfg(not(windows))]
    {
        22_631
    }
}

/// Safely synchronizes non-client Win11 DWM rounded/dark/accent borders across non-hung app windows.
pub fn sync_desktop_windows_chrome(
    mode: ThemeMode,
    accent_hex: &str,
    apply_glass_chrome: bool,
) {
    #[cfg(windows)]
    {
        let os_build = read_windows_build_number();
        if os_build < WIN11_BUILD_MIN || !is_dwm_composition_enabled() {
            return;
        }
        let border_colorref = if apply_glass_chrome {
            hex_to_colorref_bgr(accent_hex).unwrap_or(DWMWA_COLOR_DEFAULT_VALUE)
        } else {
            DWMWA_COLOR_DEFAULT_VALUE
        };
        let is_dark = matches!(mode, ThemeMode::Dark);
        if CHROME_SYNC_ACTIVE
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return;
        }
        std::thread::spawn(move || {
            apply_chrome_to_eligible_windows(is_dark, border_colorref, apply_glass_chrome);
            CHROME_SYNC_ACTIVE.store(false, Ordering::SeqCst);
        });
    }
    #[cfg(not(windows))]
    {
        let _ = (mode, accent_hex, apply_glass_chrome);
    }
}

#[cfg(windows)]
fn read_build_from_hklm() -> Option<u32> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ, REG_SZ,
        REG_VALUE_TYPE,
    };

    let subkey: Vec<u16> = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\0"
        .encode_utf16()
        .collect();
    let val_name: Vec<u16> = "CurrentBuildNumber\0".encode_utf16().collect();
    let mut hkey = HKEY::default();
    let err = unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(subkey.as_ptr()),
            0,
            KEY_READ,
            &mut hkey,
        )
    };
    if err != ERROR_SUCCESS {
        return None;
    }

    let mut buf = [0u8; 64];
    let mut size = buf.len() as u32;
    let mut kind = REG_VALUE_TYPE::default();
    let q_err = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(val_name.as_ptr()),
            None,
            Some(&mut kind),
            Some(buf.as_mut_ptr()),
            Some(&mut size),
        )
    };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    if q_err != ERROR_SUCCESS || size < 2 || (kind != REG_SZ && kind.0 != 2) {
        return None;
    }
    let units: Vec<u16> = buf[..size as usize]
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|&u| u != 0)
        .collect();
    String::from_utf16_lossy(&units).trim().parse::<u32>().ok()
}

#[cfg(windows)]
struct ChromeEnumState {
    self_pid: u32,
    is_dark: bool,
    border_colorref: u32,
    apply_glass_chrome: bool,
    touched: usize,
}

#[cfg(windows)]
fn is_shell_system_class(class_name: &str) -> bool {
    matches!(
        class_name,
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "Windows.UI.Core.CoreWindow"
            | "XamlExplorerHostIslandWindow"
            | "ForegroundStaging"
            | "MultitaskingViewFrame"
    )
}

#[cfg(windows)]
fn apply_chrome_to_eligible_windows(is_dark: bool, border_colorref: u32, apply_glass_chrome: bool) {
    use windows::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
        DWMWA_WINDOW_CORNER_PREFERENCE,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetWindowLongW, GetWindowThreadProcessId, IsHungAppWindow,
        IsIconic, IsWindowVisible, GWL_STYLE, WS_CAPTION, WS_CHILD,
    };

    const MAX_STYLED_WINDOWS: usize = 128;
    const DWMWCP_ROUND_VALUE: u32 = 2;

    unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let state = &mut *(lparam.0 as *mut ChromeEnumState);
        if state.touched >= MAX_STYLED_WINDOWS {
            return BOOL(0);
        }
        if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return BOOL(1);
        }
        if IsHungAppWindow(hwnd).as_bool() {
            return BOOL(1);
        }

        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 || pid == state.self_pid {
            return BOOL(1);
        }

        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        if (style & WS_CHILD.0) != 0 || (style & WS_CAPTION.0) == 0 {
            return BOOL(1);
        }

        let mut class_buf = [0u16; 64];
        let class_len = GetClassNameW(hwnd, &mut class_buf);
        if class_len > 0 {
            let class_name = String::from_utf16_lossy(&class_buf[..class_len as usize]);
            if is_shell_system_class(&class_name) {
                return BOOL(1);
            }
        }

        let border = state.border_colorref;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            (&border as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        );
        if state.apply_glass_chrome {
            let dark_flag: u32 = if state.is_dark { 1 } else { 0 };
            let corner_pref: u32 = DWMWCP_ROUND_VALUE;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                (&dark_flag as *const u32).cast(),
                std::mem::size_of::<u32>() as u32,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&corner_pref as *const u32).cast(),
                std::mem::size_of::<u32>() as u32,
            );
        }
        state.touched = state.touched.saturating_add(1);
        BOOL(1)
    }

    let mut payload = ChromeEnumState {
        self_pid: std::process::id(),
        is_dark,
        border_colorref,
        apply_glass_chrome,
        touched: 0,
    };
    unsafe {
        let _ = EnumWindows(Some(enum_cb), LPARAM(&mut payload as *mut ChromeEnumState as isize));
    }
}
