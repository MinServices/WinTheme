use crate::domain::theme_models::{LiveSystemAppearance, ThemeMode};
use crate::domain::WinThemeError;

/// Parsed RGB tuple from `#RRGGBB`.
pub fn parse_hex_rgb(hex: &str) -> Result<(u8, u8, u8), WinThemeError> {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() != 6 {
        return Err(WinThemeError::InvalidInput(format!(
            "accent color must be 6 hex digits: {hex}"
        )));
    }
    let r = u8::from_str_radix(&clean[0..2], 16)
        .map_err(|_| WinThemeError::InvalidInput(format!("invalid red hex in {hex}")))?;
    let g = u8::from_str_radix(&clean[2..4], 16)
        .map_err(|_| WinThemeError::InvalidInput(format!("invalid green hex in {hex}")))?;
    let b = u8::from_str_radix(&clean[4..6], 16)
        .map_err(|_| WinThemeError::InvalidInput(format!("invalid blue hex in {hex}")))?;
    Ok((r, g, b))
}

/// Converts `#RRGGBB` into Windows `AccentColor` DWORD (`0xFFBBGGRR` ABGR order).
pub fn hex_to_abgr_dword(hex: &str) -> Result<u32, WinThemeError> {
    let (r, g, b) = parse_hex_rgb(hex)?;
    Ok(0xFF00_0000 | ((b as u32) << 16) | ((g as u32) << 8) | (r as u32))
}

/// Converts `#RRGGBB` into Windows DWM `ColorizationColor` DWORD (`0xC4RRGGBB` ARGB order).
pub fn hex_to_argb_dword(hex: &str) -> Result<u32, WinThemeError> {
    let (r, g, b) = parse_hex_rgb(hex)?;
    Ok(0xC400_0000 | ((r as u32) << 16) | ((g as u32) << 8) | (b as u32))
}

/// Converts Windows `AccentColor` ABGR DWORD (`0xAABBGGRR`) back into `#RRGGBB`.
pub fn abgr_dword_to_hex(abgr: u32) -> String {
    let r = abgr & 0xFF;
    let g = (abgr >> 8) & 0xFF;
    let b = (abgr >> 16) & 0xFF;
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// Generates the 32-byte (8 RGBA swatches) `AccentPalette` blob for Windows Explorer/Taskbar.
pub fn build_accent_palette_bytes(hex: &str) -> Result<[u8; 32], WinThemeError> {
    let (r, g, b) = parse_hex_rgb(hex)?;
    let factors: [f32; 8] = [0.55, 0.36, 0.18, 0.0, -0.18, -0.35, -0.52, -0.68];
    let mut palette = [0u8; 32];

    for (idx, factor) in factors.iter().enumerate() {
        let (sr, sg, sb) = scale_rgb(r, g, b, *factor);
        let base = idx * 4;
        palette[base] = sr;
        palette[base + 1] = sg;
        palette[base + 2] = sb;
        palette[base + 3] = 0xFF;
    }
    Ok(palette)
}

/// Extracts swatch index 4 from `AccentPalette` as an opaque `0xFFBBGGRR` DWORD for `StartColorMenu`.
pub fn extract_start_color_menu_abgr(palette: &[u8; 32]) -> u32 {
    let r = palette[16] as u32;
    let g = palette[17] as u32;
    let b = palette[18] as u32;
    0xFF00_0000 | (b << 16) | (g << 8) | r
}

fn scale_rgb(r: u8, g: u8, b: u8, factor: f32) -> (u8, u8, u8) {
    let adjust = |channel: u8| -> u8 {
        let c = channel as f32;
        let next = if factor >= 0.0 {
            c + (255.0 - c) * factor
        } else {
            c * (1.0 + factor)
        };
        next.clamp(0.0, 255.0).round() as u8
    };
    (adjust(r), adjust(g), adjust(b))
}

/// Settings bundle written atomically to Personalize, DWM, Explorer Accent, and Taskbar keys.
#[derive(Debug, Clone)]
pub struct PersonalizeWriteSpec {
    pub system_mode: ThemeMode,
    pub app_mode: ThemeMode,
    pub accent_color_hex: String,
    pub enable_transparency: bool,
    pub color_prevalence: bool,
    pub taskbar_centered: Option<bool>,
    pub glass_chrome_accent: bool,
    pub current_theme_path: Option<String>,
}

/// Reads the live Windows appearance registry values without modifying system state.
pub fn read_live_appearance_from_registry(
    current_wallpaper: String,
    on_battery: bool,
    is_fullscreen_busy: bool,
) -> LiveSystemAppearance {
    #[cfg(windows)]
    {
        read_live_appearance_win32(current_wallpaper, on_battery, is_fullscreen_busy)
    }
    #[cfg(not(windows))]
    {
        LiveSystemAppearance {
            system_uses_light: false,
            apps_use_light: false,
            accent_color_hex: "#0078D4".to_string(),
            color_prevalence: false,
            enable_transparency: true,
            current_wallpaper,
            current_theme_path: String::new(),
            taskbar_centered: true,
            on_battery,
            is_fullscreen_busy,
        }
    }
}

/// Writes Personalize, DWM, and Explorer Accent settings into HKCU Registry.
pub fn write_personalize_and_accent(spec: &PersonalizeWriteSpec) -> Result<(), WinThemeError> {
    let _ = parse_hex_rgb(&spec.accent_color_hex)?;
    #[cfg(windows)]
    {
        write_personalize_win32(spec)
    }
    #[cfg(not(windows))]
    {
        Ok(())
    }
}

/// Lists installed Windows mouse cursor scheme names from HKCU Registry.
pub fn read_cursor_schemes() -> Vec<String> {
    let mut schemes = vec!["Windows Default".to_string()];
    #[cfg(windows)]
    {
        for name in enum_registry_value_names("Control Panel\\Cursors\\Schemes") {
            if !name.is_empty() && !schemes.iter().any(|s| s.eq_ignore_ascii_case(&name)) {
                schemes.push(name);
            }
        }
    }
    schemes
}

/// Lists installed Windows system sound scheme names from HKCU Registry.
pub fn read_sound_schemes() -> Vec<String> {
    let mut schemes = vec!["Windows Default".to_string(), "No Sounds".to_string()];
    #[cfg(windows)]
    {
        for subkey in enum_registry_subkey_names("AppEvents\\Schemes\\Names") {
            let label = read_hkcu_string(&format!("AppEvents\\Schemes\\Names\\{subkey}"), "")
                .filter(|v| !v.trim().is_empty())
                .unwrap_or(subkey);
            if !schemes.iter().any(|s| s.eq_ignore_ascii_case(&label)) {
                schemes.push(label);
            }
        }
    }
    schemes
}

#[cfg(windows)]
mod win32_reg {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegEnumKeyExW, RegEnumValueW, RegOpenKeyExW,
        RegQueryValueExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_BINARY,
        REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ, REG_VALUE_TYPE,
    };

    use super::*;

    pub(super) struct RegKeyGuard(pub HKEY);
    impl Drop for RegKeyGuard {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                unsafe {
                    let _ = RegCloseKey(self.0);
                }
            }
        }
    }

    pub(super) fn to_wide_z(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub(super) fn open_hkcu_read(subkey: &str) -> Option<RegKeyGuard> {
        let w = to_wide_z(subkey);
        let mut hkey = HKEY::default();
        let err = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(w.as_ptr()), 0, KEY_READ, &mut hkey) };
        if err == ERROR_SUCCESS {
            Some(RegKeyGuard(hkey))
        } else {
            None
        }
    }

    pub(super) fn create_hkcu_write(subkey: &str) -> Result<RegKeyGuard, WinThemeError> {
        let w = to_wide_z(subkey);
        let mut hkey = HKEY::default();
        let err = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(w.as_ptr()),
                0,
                PCWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE | KEY_READ,
                None,
                &mut hkey,
                None,
            )
        };
        if err != ERROR_SUCCESS {
            return Err(WinThemeError::Win32(format!(
                "RegCreateKeyExW({subkey}) failed: {}",
                err.0
            )));
        }
        Ok(RegKeyGuard(hkey))
    }

    pub(super) fn read_dword(key: &RegKeyGuard, name: &str) -> Option<u32> {
        let w = to_wide_z(name);
        let mut buf = [0u8; 4];
        let mut len = 4u32;
        let mut kind = REG_VALUE_TYPE::default();
        let err = unsafe {
            RegQueryValueExW(
                key.0,
                PCWSTR(w.as_ptr()),
                None,
                Some(&mut kind),
                Some(buf.as_mut_ptr()),
                Some(&mut len),
            )
        };
        if err != ERROR_SUCCESS || len < 4 {
            return None;
        }
        Some(u32::from_le_bytes(buf))
    }

    pub(super) fn write_dword(key: &RegKeyGuard, name: &str, value: u32) -> Result<(), WinThemeError> {
        let w = to_wide_z(name);
        let bytes = value.to_le_bytes();
        let err = unsafe { RegSetValueExW(key.0, PCWSTR(w.as_ptr()), 0, REG_DWORD, Some(&bytes)) };
        if err != ERROR_SUCCESS {
            return Err(WinThemeError::Win32(format!(
                "RegSetValueExW({name}) failed: {}",
                err.0
            )));
        }
        Ok(())
    }

    pub(super) fn write_binary(
        key: &RegKeyGuard,
        name: &str,
        bytes: &[u8],
    ) -> Result<(), WinThemeError> {
        let w = to_wide_z(name);
        let err = unsafe { RegSetValueExW(key.0, PCWSTR(w.as_ptr()), 0, REG_BINARY, Some(bytes)) };
        if err != ERROR_SUCCESS {
            return Err(WinThemeError::Win32(format!(
                "RegSetValueExW({name}) failed: {}",
                err.0
            )));
        }
        Ok(())
    }

    pub(super) fn write_sz(key: &RegKeyGuard, name: &str, value: &str) -> Result<(), WinThemeError> {
        let w_name = to_wide_z(name);
        let w_val = to_wide_z(value);
        let byte_slice =
            unsafe { std::slice::from_raw_parts(w_val.as_ptr() as *const u8, w_val.len() * 2) };
        let err = unsafe {
            RegSetValueExW(
                key.0,
                PCWSTR(w_name.as_ptr()),
                0,
                REG_SZ,
                Some(byte_slice),
            )
        };
        if err != ERROR_SUCCESS {
            return Err(WinThemeError::Win32(format!(
                "RegSetValueExW({name}) failed: {}",
                err.0
            )));
        }
        Ok(())
    }

    pub(super) fn read_hkcu_string(subkey: &str, name: &str) -> Option<String> {
        let key = open_hkcu_read(subkey)?;
        let w_name = if name.is_empty() {
            PCWSTR::null()
        } else {
            PCWSTR(to_wide_z(name).as_ptr())
        };
        let w_hold = to_wide_z(name);
        let query_ptr = if name.is_empty() {
            PCWSTR::null()
        } else {
            PCWSTR(w_hold.as_ptr())
        };
        let _ = w_name;
        let mut size = 0u32;
        let err = unsafe { RegQueryValueExW(key.0, query_ptr, None, None, None, Some(&mut size)) };
        if err != ERROR_SUCCESS || size < 2 || size > 4096 {
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        let mut kind = REG_VALUE_TYPE::default();
        let err2 = unsafe {
            RegQueryValueExW(
                key.0,
                query_ptr,
                None,
                Some(&mut kind),
                Some(buf.as_mut_ptr()),
                Some(&mut size),
            )
        };
        if err2 != ERROR_SUCCESS || (kind != REG_SZ && kind.0 != 2) {
            return None;
        }
        let units: Vec<u16> = buf[..size as usize]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .take_while(|&u| u != 0)
            .collect();
        Some(String::from_utf16_lossy(&units))
    }

    pub(super) fn enum_registry_value_names(subkey: &str) -> Vec<String> {
        let Some(key) = open_hkcu_read(subkey) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for idx in 0..128u32 {
            let mut buf = [0u16; 260];
            let mut cch = buf.len() as u32;
            let err = unsafe {
                RegEnumValueW(
                    key.0,
                    idx,
                    windows::core::PWSTR(buf.as_mut_ptr()),
                    &mut cch,
                    None,
                    None,
                    None,
                    None,
                )
            };
            if err != ERROR_SUCCESS {
                break;
            }
            let name = String::from_utf16_lossy(&buf[..cch as usize]);
            if !name.is_empty() {
                out.push(name);
            }
        }
        out
    }

    pub(super) fn enum_registry_subkey_names(subkey: &str) -> Vec<String> {
        let Some(key) = open_hkcu_read(subkey) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for idx in 0..128u32 {
            let mut buf = [0u16; 260];
            let mut cch = buf.len() as u32;
            let err = unsafe {
                RegEnumKeyExW(
                    key.0,
                    idx,
                    windows::core::PWSTR(buf.as_mut_ptr()),
                    &mut cch,
                    None,
                    windows::core::PWSTR::null(),
                    None,
                    None,
                )
            };
            if err != ERROR_SUCCESS {
                break;
            }
            let name = String::from_utf16_lossy(&buf[..cch as usize]);
            if !name.is_empty() {
                out.push(name);
            }
        }
        out
    }
}

#[cfg(windows)]
use win32_reg::{
    create_hkcu_write, enum_registry_subkey_names, enum_registry_value_names, open_hkcu_read,
    read_dword, read_hkcu_string, write_binary, write_dword, write_sz,
};

#[cfg(windows)]
fn read_live_appearance_win32(
    current_wallpaper: String,
    on_battery: bool,
    is_fullscreen_busy: bool,
) -> LiveSystemAppearance {
    const PERSONALIZE_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize";
    const DWM_KEY: &str = "Software\\Microsoft\\Windows\\DWM";
    const THEMES_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes";

    let personalize = open_hkcu_read(PERSONALIZE_KEY);
    let system_uses_light = personalize
        .as_ref()
        .and_then(|k| read_dword(k, "SystemUsesLightTheme"))
        .map(|v| v != 0)
        .unwrap_or(false);
    let apps_use_light = personalize
        .as_ref()
        .and_then(|k| read_dword(k, "AppsUseLightTheme"))
        .map(|v| v != 0)
        .unwrap_or(false);
    let color_prevalence = personalize
        .as_ref()
        .and_then(|k| read_dword(k, "ColorPrevalence"))
        .map(|v| v != 0)
        .unwrap_or(false);
    let enable_transparency = personalize
        .as_ref()
        .and_then(|k| read_dword(k, "EnableTransparency"))
        .map(|v| v != 0)
        .unwrap_or(true);

    let dwm = open_hkcu_read(DWM_KEY);
    let accent_color_hex = dwm
        .as_ref()
        .and_then(|k| read_dword(k, "AccentColor"))
        .map(abgr_dword_to_hex)
        .unwrap_or_else(|| "#0078D4".to_string());

    let current_theme_path = read_hkcu_string(THEMES_KEY, "CurrentTheme").unwrap_or_default();
    const EXPLORER_ADV_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced";
    let taskbar_centered = open_hkcu_read(EXPLORER_ADV_KEY)
        .and_then(|k| read_dword(&k, "TaskbarAl"))
        .map(|v| v != 0)
        .unwrap_or(true);

    LiveSystemAppearance {
        system_uses_light,
        apps_use_light,
        accent_color_hex,
        color_prevalence,
        enable_transparency,
        current_wallpaper,
        current_theme_path,
        taskbar_centered,
        on_battery,
        is_fullscreen_busy,
    }
}

#[cfg(windows)]
fn write_personalize_win32(spec: &PersonalizeWriteSpec) -> Result<(), WinThemeError> {
    const PERSONALIZE_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize";
    const DWM_KEY: &str = "Software\\Microsoft\\Windows\\DWM";
    const ACCENT_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Accent";
    const EXPLORER_ADV_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced";

    let sys_dword = u32::from(matches!(spec.system_mode, ThemeMode::Light));
    let app_dword = u32::from(matches!(spec.app_mode, ThemeMode::Light));
    let transp_dword = u32::from(spec.enable_transparency);
    let prev_dword = u32::from(spec.color_prevalence);
    // Windows 11 Personalize disallows accent color prevalence on a Light taskbar.
    let personalize_prev_dword = if matches!(spec.system_mode, ThemeMode::Light) {
        0
    } else {
        prev_dword
    };

    let p_key = create_hkcu_write(PERSONALIZE_KEY)?;
    write_dword(&p_key, "SystemUsesLightTheme", sys_dword)?;
    write_dword(&p_key, "AppsUseLightTheme", app_dword)?;
    write_dword(&p_key, "EnableTransparency", transp_dword)?;
    write_dword(&p_key, "ColorPrevalence", personalize_prev_dword)?;

    let abgr = hex_to_abgr_dword(&spec.accent_color_hex)?;
    let argb = hex_to_argb_dword(&spec.accent_color_hex)?;
    let dwm_key = create_hkcu_write(DWM_KEY)?;
    write_dword(&dwm_key, "AccentColor", abgr)?;
    write_dword(&dwm_key, "ColorizationColor", argb)?;
    write_dword(&dwm_key, "ColorizationAfterglow", argb)?;
    write_dword(&dwm_key, "ColorPrevalence", prev_dword)?;
    if spec.glass_chrome_accent {
        let inactive_abgr = (abgr & 0x00FF_FFFF) | 0xA800_0000;
        let _ = write_dword(&dwm_key, "EnableWindowColorization", 1);
        let _ = write_dword(&dwm_key, "ColorizationColorBalance", 44);
        let _ = write_dword(&dwm_key, "AccentColorInactive", inactive_abgr);
    }

    let palette = build_accent_palette_bytes(&spec.accent_color_hex)?;
    let start_color_menu = extract_start_color_menu_abgr(&palette);
    let accent_key = create_hkcu_write(ACCENT_KEY)?;
    write_binary(&accent_key, "AccentPalette", &palette)?;
    write_dword(&accent_key, "StartColorMenu", start_color_menu)?;
    write_dword(&accent_key, "AccentColorMenu", abgr)?;

    if let Some(centered) = spec.taskbar_centered {
        let adv_key = create_hkcu_write(EXPLORER_ADV_KEY)?;
        let _ = write_dword(&adv_key, "TaskbarAl", u32::from(centered));
    }

    if let Some(theme_path) = spec
        .current_theme_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        const THEMES_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes";
        let themes_key = create_hkcu_write(THEMES_KEY)?;
        write_sz(&themes_key, "CurrentTheme", theme_path)?;
    }

    Ok(())
}
