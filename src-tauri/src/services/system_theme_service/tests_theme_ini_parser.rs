use std::path::Path;

use crate::domain::theme_models::{BuiltinThemeCategory, ThemeMode};

use super::theme_ini_parser::{
    decode_theme_file_bytes, expand_windows_env_vars, parse_colorization_dword_to_hex,
    parse_theme_ini_content, validate_safe_file_path,
};

#[test]
fn parses_colorization_dword_formats_accurately() {
    assert_eq!(parse_colorization_dword_to_hex("0X7F0078D4"), "#0078D4");
    assert_eq!(parse_colorization_dword_to_hex("0xc4e74856"), "#E74856");
    assert_eq!(parse_colorization_dword_to_hex("3297131732"), "#863CD4");
    assert_eq!(parse_colorization_dword_to_hex("invalid"), "#0078D4");
}

#[test]
fn rejects_parent_traversal_paths() {
    let bad = Path::new("C:\\Windows\\Resources\\..\\secret.theme");
    assert!(validate_safe_file_path(bad).is_err());

    let ok = Path::new("C:\\Windows\\Resources\\Themes\\dark.theme");
    assert!(validate_safe_file_path(ok).is_ok());
}

#[test]
fn decodes_utf16le_bom_and_parses_dark_theme_ini() {
    let ini_text = "\
[Theme]
DisplayName=Midnight Slate

[Control Panel\\Desktop]
Wallpaper=%SystemRoot%\\Web\\Wallpaper\\Windows\\img19.jpg

[VisualStyles]
SystemMode=Dark
AppMode=Dark
ColorizationColor=0XC4107C10
EnableTransparency=1
ColorPrevalence=1
";
    let mut utf16_bytes = vec![0xFFu8, 0xFEu8];
    for unit in ini_text.encode_utf16() {
        utf16_bytes.extend_from_slice(&unit.to_le_bytes());
    }

    let decoded = decode_theme_file_bytes(&utf16_bytes);
    let path = Path::new("C:\\Windows\\Resources\\Themes\\dark.theme");
    let parsed = parse_theme_ini_content(
        &decoded,
        path,
        BuiltinThemeCategory::System,
        "c:\\windows\\resources\\themes\\dark.theme",
    );

    assert_eq!(parsed.name, "Midnight Slate");
    assert_eq!(parsed.system_mode, ThemeMode::Dark);
    assert_eq!(parsed.app_mode, ThemeMode::Dark);
    assert_eq!(parsed.accent_color_hex, "#107C10");
    assert!(parsed.enable_transparency);
    assert!(parsed.color_prevalence);
    assert!(parsed.is_active);
    assert!(parsed.wallpaper_path.ends_with("\\Web\\Wallpaper\\Windows\\img19.jpg"));
}

#[test]
fn expands_environment_tokens_cleanly() {
    let expanded = expand_windows_env_vars("\"%SystemRoot%\\Cursors\\arrow.cur\"");
    assert!(!expanded.contains("%SystemRoot%"));
    assert!(expanded.ends_with("\\Cursors\\arrow.cur"));

    let res_expanded = expand_windows_env_vars("%ResourceDir%\\Themes\\aero.theme");
    assert!(!res_expanded.contains("%ResourceDir%"));
    assert!(res_expanded.ends_with("\\Resources\\Themes\\aero.theme"));
}

#[test]
fn falls_back_to_slideshow_item0_when_desktop_wallpaper_missing() {
    let ini_text = "\
[Theme]
DisplayName=Spotlight Slideshow

[Control Panel\\Desktop]
Wallpaper=

[Slideshow]
ImagesRootPath=%SystemRoot%\\Web\\Wallpaper
Item0Path=%SystemRoot%\\Web\\Wallpaper\\ThemeA\\img20.jpg
";
    let path = Path::new("C:\\Users\\Demo\\AppData\\Local\\Microsoft\\Windows\\Themes\\custom.theme");
    let parsed = parse_theme_ini_content(ini_text, path, BuiltinThemeCategory::UserInstalled, "");
    assert!(parsed.is_slideshow);
    assert!(!parsed.wallpaper_path.is_empty());
}
