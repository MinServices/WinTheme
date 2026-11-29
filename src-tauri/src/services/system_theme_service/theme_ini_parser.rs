use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

use crate::domain::theme_models::{
    BuiltinThemeCategory, ThemeMode, WallpaperFitStyle, WindowsBuiltinTheme,
};
use crate::domain::WinThemeError;

/// Decodes raw bytes of a Windows `.theme` file supporting UTF-8, UTF-16LE/BE BOM, and ANSI fallback.
pub fn decode_theme_file_bytes(raw: &[u8]) -> String {
    if raw.starts_with(&[0xFF, 0xFE]) {
        return decode_utf16_pairs(&raw[2..], false);
    }
    if raw.starts_with(&[0xFE, 0xFF]) {
        return decode_utf16_pairs(&raw[2..], true);
    }
    if let Some(stripped) = raw.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(stripped).into_owned();
    }
    if let Ok(utf8) = std::str::from_utf8(raw) {
        return utf8.to_string();
    }
    raw.iter().map(|&b| b as char).collect()
}

fn decode_utf16_pairs(bytes: &[u8], big_endian: bool) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| {
            if big_endian {
                u16::from_be_bytes([pair[0], pair[1]])
            } else {
                u16::from_le_bytes([pair[0], pair[1]])
            }
        })
        .collect();
    String::from_utf16_lossy(&units)
}

/// Validates that a file path contains no `..` traversal components and is not a reparse point.
pub fn validate_safe_file_path(path: &Path) -> Result<PathBuf, WinThemeError> {
    if path.as_os_str().is_empty() {
        return Err(WinThemeError::UnsafePath("empty file path".to_string()));
    }
    let has_parent_dir = path
        .components()
        .any(|comp| matches!(comp, Component::ParentDir));
    if has_parent_dir {
        return Err(WinThemeError::UnsafePath(format!(
            "parent traversal rejected: {}",
            path.display()
        )));
    }
    check_no_reparse_point(path)?;
    Ok(path.to_path_buf())
}

#[cfg(windows)]
fn check_no_reparse_point(path: &Path) -> Result<(), WinThemeError> {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return Ok(());
    };
    if (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
        return Err(WinThemeError::UnsafePath(format!(
            "reparse point / symlink rejected: {}",
            path.display()
        )));
    }
    Ok(())
}

#[cfg(not(windows))]
fn check_no_reparse_point(_path: &Path) -> Result<(), WinThemeError> {
    Ok(())
}

/// Expands common Windows environment variables (`%SystemRoot%`, `%LOCALAPPDATA%`, etc.) safely.
pub fn expand_windows_env_vars(raw: &str) -> String {
    let trimmed = raw.trim().trim_matches('"');
    if trimmed.is_empty() {
        return String::new();
    }
    let system_root = std::env::var("SystemRoot")
        .or_else(|_| std::env::var("WINDIR"))
        .unwrap_or_else(|_| "C:\\Windows".to_string());
    let resource_dir = format!("{system_root}\\Resources");
    let local_app_data = std::env::var("LOCALAPPDATA").unwrap_or_default();
    let app_data = std::env::var("APPDATA").unwrap_or_default();
    let user_profile = std::env::var("USERPROFILE").unwrap_or_default();
    let system_drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".to_string());

    let mut out = trimmed.to_string();
    let replacements = [
        ("%SystemRoot%", system_root.as_str()),
        ("%systemroot%", system_root.as_str()),
        ("%WinDir%", system_root.as_str()),
        ("%windir%", system_root.as_str()),
        ("%ResourceDir%", resource_dir.as_str()),
        ("%resourcedir%", resource_dir.as_str()),
        ("%LOCALAPPDATA%", local_app_data.as_str()),
        ("%LocalAppData%", local_app_data.as_str()),
        ("%APPDATA%", app_data.as_str()),
        ("%USERPROFILE%", user_profile.as_str()),
        ("%UserProfile%", user_profile.as_str()),
        ("%SystemDrive%", system_drive.as_str()),
    ];
    for (token, value) in replacements {
        if !value.is_empty() {
            out = out.replace(token, value);
        }
    }
    out
}

/// Converts a Windows `.theme` `ColorizationColor` token (`0xAARRGGBB` or decimal) into `#RRGGBB`.
pub fn parse_colorization_dword_to_hex(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "#0078D4".to_string();
    }
    let hex_body = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"));
    let value = match hex_body {
        Some(h) => u32::from_str_radix(h.trim(), 16).ok(),
        None => trimmed.parse::<u32>().ok(),
    };
    let Some(argb) = value else {
        return "#0078D4".to_string();
    };
    let r = (argb >> 16) & 0xFF;
    let g = (argb >> 8) & 0xFF;
    let b = argb & 0xFF;
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// Resolves `@%SystemRoot%\System32\themeui.dll,-2013` resource strings via Win32 `SHLoadIndirectString`.
pub fn resolve_indirect_display_name(raw: &str, fallback_stem: &str) -> String {
    let clean = raw.trim();
    if clean.is_empty() {
        return fallback_stem.to_string();
    }
    if !clean.starts_with('@') {
        return clean.to_string();
    }
    #[cfg(windows)]
    if let Some(resolved) = try_sh_load_indirect_string(clean) {
        return resolved;
    }
    fallback_stem.to_string()
}

#[cfg(windows)]
fn try_sh_load_indirect_string(source: &str) -> Option<String> {
    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::SHLoadIndirectString;

    let mut wide_src: Vec<u16> = source.encode_utf16().chain(std::iter::once(0)).collect();
    let _ = &wide_src;
    let mut out_buf = [0u16; 260];
    let res = unsafe {
        SHLoadIndirectString(PCWSTR(wide_src.as_mut_ptr()), &mut out_buf, None)
    };
    if res.is_err() {
        return None;
    }
    let len = out_buf.iter().position(|&c| c == 0).unwrap_or(out_buf.len());
    let text = String::from_utf16_lossy(&out_buf[..len]).trim().to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

/// Parses a `.theme` INI text body into a normalized `WindowsBuiltinTheme` model.
pub fn parse_theme_ini_content(
    content: &str,
    file_path: &Path,
    category: BuiltinThemeCategory,
    active_theme_path: &str,
) -> WindowsBuiltinTheme {
    let sections = parse_ini_sections(content);
    let stem = file_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Windows Theme");

    let raw_display = get_ini(&sections, "theme", "displayname").unwrap_or_default();
    let name = resolve_indirect_display_name(&raw_display, stem);

    let raw_sys = get_ini(&sections, "visualstyles", "systemmode");
    let raw_app = get_ini(&sections, "visualstyles", "appmode");
    let system_mode = parse_theme_mode(raw_sys.as_deref().or(raw_app.as_deref()), stem, &name);
    let app_mode = parse_theme_mode(raw_app.as_deref().or(raw_sys.as_deref()), stem, &name);

    let raw_color = get_ini(&sections, "visualstyles", "colorizationcolor").unwrap_or_default();
    let accent_color_hex = parse_colorization_dword_to_hex(&raw_color);

    let wallpaper_path = resolve_best_wallpaper_path(&sections);
    let wallpaper_style = resolve_theme_wallpaper_style(&sections);
    let slideshow_root = get_ini(&sections, "slideshow", "imagesrootpath")
        .or_else(|| get_ini(&sections, "slideshow", "imagesrootpidl"))
        .unwrap_or_default();
    let is_slideshow = !slideshow_root.trim().is_empty();

    let transparency_raw = get_ini(&sections, "visualstyles", "enabletransparency");
    let enable_transparency = transparency_raw
        .as_deref()
        .map(|v| v.trim() != "0")
        .unwrap_or(true);
    let color_prevalence = get_ini(&sections, "visualstyles", "colorprevalence")
        .as_deref()
        .map(|v| v.trim() == "1")
        .unwrap_or(false);

    let cursor_scheme = get_ini(&sections, "control panel\\cursors", "defaultvalue")
        .unwrap_or_else(|| "Windows Default".to_string());
    let sound_scheme = get_ini(&sections, "sounds", "scheme.default")
        .unwrap_or_else(|| "Windows Default".to_string());

    let path_str = file_path.to_string_lossy().to_string();
    let is_active = !active_theme_path.is_empty()
        && path_str.eq_ignore_ascii_case(active_theme_path.trim());

    WindowsBuiltinTheme {
        id: build_theme_id(&path_str),
        name,
        file_path: path_str,
        category,
        system_mode,
        app_mode,
        accent_color_hex,
        wallpaper_path,
        wallpaper_style,
        is_slideshow,
        enable_transparency,
        color_prevalence,
        cursor_scheme,
        sound_scheme,
        is_active,
    }
}

fn parse_ini_sections(content: &str) -> HashMap<String, HashMap<String, String>> {
    let mut map: HashMap<String, HashMap<String, String>> = HashMap::new();
    let mut current_section = String::new();

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') && line.len() >= 2 {
            current_section = line[1..line.len() - 1].trim().to_ascii_lowercase();
            map.entry(current_section.clone()).or_default();
            continue;
        }
        let Some((key, val)) = line.split_once('=') else {
            continue;
        };
        map.entry(current_section.clone())
            .or_default()
            .insert(key.trim().to_ascii_lowercase(), val.trim().to_string());
    }
    map
}

fn get_ini(
    sections: &HashMap<String, HashMap<String, String>>,
    section: &str,
    key: &str,
) -> Option<String> {
    sections
        .get(section)
        .and_then(|sec| sec.get(key))
        .cloned()
}

fn resolve_theme_wallpaper_style(
    sections: &HashMap<String, HashMap<String, String>>,
) -> WallpaperFitStyle {
    if let Some(style_raw) = get_ini(sections, "control panel\\desktop", "wallpaperstyle") {
        let tile_raw =
            get_ini(sections, "control panel\\desktop", "tilewallpaper").unwrap_or_else(|| "0".to_string());
        return WallpaperFitStyle::from_registry_pair(&style_raw, &tile_raw);
    }
    let Some(pos_raw) = get_ini(sections, "control panel\\desktop", "pictureposition") else {
        return WallpaperFitStyle::Fill;
    };
    match pos_raw.trim() {
        "10" | "4" => WallpaperFitStyle::Fill,
        "6" | "3" => WallpaperFitStyle::Fit,
        "2" => WallpaperFitStyle::Stretch,
        "1" => WallpaperFitStyle::Tile,
        "0" => WallpaperFitStyle::Center,
        "22" | "5" => WallpaperFitStyle::Span,
        _ => WallpaperFitStyle::Fill,
    }
}

fn contains_token(haystack: &str, tokens: &[&str]) -> bool {
    haystack
        .split(|c: char| !c.is_alphanumeric())
        .any(|word| tokens.contains(&word))
}

fn parse_theme_mode(raw_mode: Option<&str>, file_stem: &str, display_name: &str) -> ThemeMode {
    if let Some(mode_val) = raw_mode {
        let lower = mode_val.trim().to_ascii_lowercase();
        if lower == "dark" || lower == "0" {
            return ThemeMode::Dark;
        }
        if lower == "light" || lower == "1" {
            return ThemeMode::Light;
        }
    }
    let stem_lower = file_stem.to_lowercase();
    let display_lower = display_name.to_lowercase();
    if stem_lower.contains("dark")
        || stem_lower.contains("hc")
        || stem_lower.contains("night")
        || contains_token(&stem_lower, &["toi", "tối"])
        || contains_token(&display_lower, &["dark", "night", "toi", "tối"])
    {
        return ThemeMode::Dark;
    }
    if stem_lower.contains("light")
        || contains_token(&stem_lower, &["sang", "sáng"])
        || contains_token(&display_lower, &["light", "sang", "sáng"])
    {
        return ThemeMode::Light;
    }
    ThemeMode::Light
}

fn resolve_best_wallpaper_path(sections: &HashMap<String, HashMap<String, String>>) -> String {
    let raw_wallpaper = get_ini(sections, "control panel\\desktop", "wallpaper").unwrap_or_default();
    let expanded_wallpaper = expand_windows_env_vars(&raw_wallpaper);
    if !expanded_wallpaper.is_empty() && Path::new(&expanded_wallpaper).is_file() {
        return expanded_wallpaper;
    }

    let raw_item0 = get_ini(sections, "slideshow", "item0path").unwrap_or_default();
    let expanded_item0 = expand_windows_env_vars(&raw_item0);
    if !expanded_item0.is_empty() && Path::new(&expanded_item0).is_file() {
        return expanded_item0;
    }

    let raw_root = get_ini(sections, "slideshow", "imagesrootpath").unwrap_or_default();
    let expanded_root = expand_windows_env_vars(&raw_root);
    if !expanded_root.is_empty() {
        if let Some(found) = find_first_image_in_dir(Path::new(&expanded_root), 1) {
            return found;
        }
    }

    if !expanded_wallpaper.is_empty() {
        return expanded_wallpaper;
    }
    expanded_item0
}

fn find_first_image_in_dir(dir: &Path, max_depth: usize) -> Option<String> {
    if validate_safe_file_path(dir).is_err() || !dir.is_dir() {
        return None;
    }
    let entries = std::fs::read_dir(dir).ok()?;
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();

    for path in &paths {
        if path.is_file() && is_supported_wallpaper_ext(path) && validate_safe_file_path(path).is_ok()
        {
            return Some(path.to_string_lossy().to_string());
        }
    }

    if max_depth == 0 {
        return None;
    }
    paths
        .into_iter()
        .filter(|p| p.is_dir())
        .find_map(|sub| find_first_image_in_dir(&sub, max_depth - 1))
}

fn is_supported_wallpaper_ext(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "jpg" | "jpeg" | "png" | "webp" | "bmp"
    )
}

fn build_theme_id(path: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in path.to_ascii_lowercase().as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("win-{hash:016x}")
}
