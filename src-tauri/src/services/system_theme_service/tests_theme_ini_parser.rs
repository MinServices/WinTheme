use std::path::Path;

use crate::domain::theme_models::{BuiltinThemeCategory, ThemeMode, WallpaperFitStyle};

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
WallpaperStyle=10
TileWallpaper=0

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
    assert_eq!(parsed.wallpaper_style, WallpaperFitStyle::Fill);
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
WallpaperStyle=6

[Slideshow]
ImagesRootPath=%SystemRoot%\\Web\\Wallpaper
Item0Path=%SystemRoot%\\Web\\Wallpaper\\ThemeA\\img20.jpg
";
    let path = Path::new("C:\\Users\\Demo\\AppData\\Local\\Microsoft\\Windows\\Themes\\custom.theme");
    let parsed = parse_theme_ini_content(ini_text, path, BuiltinThemeCategory::UserInstalled, "");
    assert!(parsed.is_slideshow);
    assert_eq!(parsed.wallpaper_style, WallpaperFitStyle::Fit);
    assert!(!parsed.wallpaper_path.is_empty());
}

#[test]
fn parses_user_saved_sang_and_toi_themes_with_picture_position() {
    let sang_ini = "\
[Theme]
DisplayName=Sang

[Control Panel\\Desktop]
Wallpaper=%SystemRoot%\\web\\wallpaper\\Windows\\img0.jpg
PicturePosition=4

[VisualStyles]
SystemMode=Light
AppMode=Light
ColorizationColor=0XC40078D4
";
    let toi_ini = "\
[Theme]
DisplayName=Toi

[Control Panel\\Desktop]
Wallpaper=%SystemRoot%\\web\\wallpaper\\Windows\\img19.jpg
PicturePosition=4

[VisualStyles]
SystemMode=Dark
AppMode=Dark
ColorizationColor=0XC40078D4
";
    let custom_ini = "\
[Theme]
DisplayName=Unsaved Theme

[Control Panel\\Desktop]
Wallpaper=%SystemRoot%\\web\\wallpaper\\Windows\\img0.jpg
PicturePosition=3

[VisualStyles]
AppMode=Dark
";

    let sang = parse_theme_ini_content(
        sang_ini,
        Path::new("C:\\Users\\Demo\\AppData\\Local\\Microsoft\\Windows\\Themes\\Sang.theme"),
        BuiltinThemeCategory::UserInstalled,
        "",
    );
    assert_eq!(sang.system_mode, ThemeMode::Light);
    assert_eq!(sang.app_mode, ThemeMode::Light);
    assert_eq!(sang.wallpaper_style, WallpaperFitStyle::Fill);

    let toi = parse_theme_ini_content(
        toi_ini,
        Path::new("C:\\Users\\Demo\\AppData\\Local\\Microsoft\\Windows\\Themes\\Toi.theme"),
        BuiltinThemeCategory::UserInstalled,
        "",
    );
    assert_eq!(toi.system_mode, ThemeMode::Dark);
    assert_eq!(toi.app_mode, ThemeMode::Dark);
    assert_eq!(toi.wallpaper_style, WallpaperFitStyle::Fill);

    let custom = parse_theme_ini_content(
        custom_ini,
        Path::new("C:\\Users\\Demo\\AppData\\Local\\Microsoft\\Windows\\Themes\\Custom.theme"),
        BuiltinThemeCategory::UserInstalled,
        "",
    );
    assert_eq!(custom.system_mode, ThemeMode::Dark);
    assert_eq!(custom.app_mode, ThemeMode::Dark);
    assert_eq!(custom.wallpaper_style, WallpaperFitStyle::Fit);
}

#[test]
fn infers_dark_or_light_from_vietnamese_theme_names_when_mode_omitted() {
    let path = Path::new("C:\\Users\\Demo\\AppData\\Local\\Microsoft\\Windows\\Themes\\Toi.theme");
    let parsed = parse_theme_ini_content(
        "[Theme]\nDisplayName=Giao dien Tối\n",
        path,
        BuiltinThemeCategory::UserInstalled,
        "",
    );
    assert_eq!(parsed.system_mode, ThemeMode::Dark);
    assert_eq!(parsed.app_mode, ThemeMode::Dark);
}
