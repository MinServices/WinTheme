use std::path::Path;

use crate::domain::theme_models::WallpaperFitStyle;

use super::media_server::{parse_byte_range, LocalMediaServer};
use super::registry_personalize::{
    abgr_dword_to_hex, build_accent_palette_bytes, extract_start_color_menu_abgr,
    hex_to_abgr_dword, hex_to_argb_dword,
};
use super::startup_registry::{
    build_startup_command_value, is_startup_approved_bytes_enabled, is_temp_or_dev_binary_path,
    parse_executable_from_run_command, resolve_preferred_startup_exe,
};
use super::wallpaper_controller::{is_taskbar_tray_class, push_unique_hwnd};
use super::wallpaper_preview::{
    classify_wallpaper_media, encode_base64_standard, is_live_desktop_media,
    load_wallpaper_preview_data_url, WallpaperMediaKind,
};
use crate::test_support::create_temp_test_dir;

#[test]
fn converts_hex_to_windows_dwm_byte_orders() {
    let hex = "#1A73E8";
    let abgr = hex_to_abgr_dword(hex).expect("valid hex");
    let argb = hex_to_argb_dword(hex).expect("valid hex");

    assert_eq!(abgr, 0xFFE8_731A);
    assert_eq!(argb, 0xC41A_73E8);
    assert_eq!(abgr_dword_to_hex(abgr), "#1A73E8");
}

#[test]
fn generates_32_byte_accent_palette_with_opaque_alpha() {
    let palette = build_accent_palette_bytes("#0078D4").expect("palette");
    assert_eq!(palette.len(), 32);
    for swatch_idx in 0..8 {
        assert_eq!(palette[swatch_idx * 4 + 3], 0xFF);
    }
    assert_eq!(palette[12], 0x00);
    assert_eq!(palette[13], 0x78);
    assert_eq!(palette[14], 0xD4);

    let start_color = extract_start_color_menu_abgr(&palette);
    assert_eq!(start_color >> 24, 0xFF);
    assert_eq!(start_color & 0xFF, palette[16] as u32);
    assert_eq!((start_color >> 8) & 0xFF, palette[17] as u32);
    assert_eq!((start_color >> 16) & 0xFF, palette[18] as u32);
}

#[test]
fn formats_startup_registry_command_with_minimized_flag() {
    let exe = Path::new("C:\\Program Files\\WinTheme\\wintheme.exe");
    assert_eq!(
        build_startup_command_value(exe, true),
        "\"C:\\Program Files\\WinTheme\\wintheme.exe\" --minimized"
    );
    assert_eq!(
        build_startup_command_value(exe, false),
        "\"C:\\Program Files\\WinTheme\\wintheme.exe\""
    );
}

#[test]
fn parses_run_commands_and_detects_dev_temp_and_approval_flags() {
    assert_eq!(
        parse_executable_from_run_command("\"C:\\Program Files\\WinTheme\\wintheme.exe\" --minimized"),
        Some(Path::new("C:\\Program Files\\WinTheme\\wintheme.exe").to_path_buf())
    );
    assert_eq!(
        parse_executable_from_run_command("C:\\Program Files\\WinTheme\\wintheme.exe --minimized"),
        Some(Path::new("C:\\Program Files\\WinTheme\\wintheme.exe").to_path_buf())
    );
    assert_eq!(parse_executable_from_run_command("   "), None);
    assert_eq!(parse_executable_from_run_command("\"C:\\unclosed.exe"), None);

    assert!(is_temp_or_dev_binary_path(Path::new(
        "C:\\Users\\Min\\AppData\\Local\\Temp\\wt_target\\debug\\wintheme.exe"
    )));
    assert!(is_temp_or_dev_binary_path(Path::new(
        "H:\\Project\\Windows app\\WinTheme\\src-tauri\\target\\debug\\wintheme.exe"
    )));
    assert!(!is_temp_or_dev_binary_path(Path::new(
        "C:\\Program Files\\WinTheme\\wintheme.exe"
    )));
    assert!(!is_temp_or_dev_binary_path(Path::new(
        "C:\\Users\\Min\\AppData\\Local\\Programs\\WinTheme\\wintheme.exe"
    )));

    assert!(is_startup_approved_bytes_enabled(&[]));
    assert!(is_startup_approved_bytes_enabled(&[0x02, 0, 0, 0]));
    assert!(is_startup_approved_bytes_enabled(&[0x06, 0, 0, 0]));
    assert!(!is_startup_approved_bytes_enabled(&[0x03, 0, 0, 0, 0x56]));
    assert!(!is_startup_approved_bytes_enabled(&[0x01]));
}

#[test]
fn redirects_dev_temp_exe_to_existing_installed_candidate() {
    let dir = create_temp_test_dir("startup_exe_pref");
    let installed = dir.join("wintheme.exe");
    std::fs::write(&installed, b"MZ").expect("write dummy exe");

    let dev_exe = Path::new("C:\\Users\\Min\\AppData\\Local\\Temp\\wt_target\\debug\\wintheme.exe");
    assert_eq!(
        resolve_preferred_startup_exe(dev_exe, std::slice::from_ref(&installed)),
        installed
    );

    let prod_exe = Path::new("C:\\Program Files\\WinTheme\\wintheme.exe");
    let missing = dir.join("missing.exe");
    assert_eq!(resolve_preferred_startup_exe(prod_exe, &[missing]), prod_exe);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn maps_wallpaper_fit_styles_roundtrip() {
    for style in [
        WallpaperFitStyle::Fill,
        WallpaperFitStyle::Fit,
        WallpaperFitStyle::Stretch,
        WallpaperFitStyle::Tile,
        WallpaperFitStyle::Center,
        WallpaperFitStyle::Span,
    ] {
        let (ws, tile) = style.to_registry_pair();
        assert_eq!(WallpaperFitStyle::from_registry_pair(ws, tile), style);
    }
}

#[test]
fn encodes_base64_and_loads_wallpaper_data_url() {
    assert_eq!(encode_base64_standard(b""), "");
    assert_eq!(encode_base64_standard(b"f"), "Zg==");
    assert_eq!(encode_base64_standard(b"foobar"), "Zm9vYmFy");

    let dir = create_temp_test_dir("wallpaper_preview");
    let png_path = dir.join("sample.png");
    let dummy_png = [0x89u8, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
    std::fs::write(&png_path, dummy_png).expect("write dummy png");

    let data_url = load_wallpaper_preview_data_url(&png_path.to_string_lossy())
        .expect("load preview")
        .expect("some data url");
    assert!(data_url.starts_with("data:image/png;base64,"));

    let bad_traversal = dir.join("..\\evil.png");
    assert!(load_wallpaper_preview_data_url(&bad_traversal.to_string_lossy()).is_err());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn classifies_static_animated_and_video_wallpaper_media() {
    assert_eq!(
        classify_wallpaper_media(Path::new("wall.jpg")),
        Some((WallpaperMediaKind::StaticImage, "image/jpeg"))
    );
    assert_eq!(
        classify_wallpaper_media(Path::new("anim.GIF")),
        Some((WallpaperMediaKind::AnimatedImage, "image/gif"))
    );
    assert_eq!(
        classify_wallpaper_media(Path::new("loop.mp4")),
        Some((WallpaperMediaKind::Video, "video/mp4"))
    );
    assert!(is_live_desktop_media(Path::new("scene.webm")));
    assert!(is_live_desktop_media(Path::new("anime.gif")));
    assert!(!is_live_desktop_media(Path::new("photo.jpg")));
}

#[test]
fn parses_http_byte_ranges_and_streams_partial_content() {
    use std::io::{Read, Write};
    use std::net::TcpStream;

    assert_eq!(parse_byte_range("bytes=0-3", 10), Some((0, 3)));
    assert_eq!(parse_byte_range("bytes=5-", 10), Some((5, 9)));
    assert_eq!(parse_byte_range("bytes=-4", 10), Some((6, 9)));
    assert_eq!(parse_byte_range("bytes=15-20", 10), None);

    let dir = create_temp_test_dir("media_server");
    let mp4_path = dir.join("clip.mp4");
    std::fs::write(&mp4_path, b"0123456789ABCDEF").expect("write mock mp4");

    let server = LocalMediaServer::start().expect("start media server");
    let url = server
        .register_media_file(&mp4_path.to_string_lossy())
        .expect("register")
        .expect("registered url");

    let path_part = url
        .split_once(&format!("127.0.0.1:{}", server.port()))
        .map(|(_, rest)| rest)
        .expect("url path");

    let mut stream = TcpStream::connect(("127.0.0.1", server.port())).expect("connect media");
    let req = format!(
        "GET {path_part} HTTP/1.1\r\nHost: 127.0.0.1\r\nRange: bytes=2-5\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(req.as_bytes()).expect("send range req");

    let mut resp = String::new();
    stream.read_to_string(&mut resp).expect("read range resp");
    assert!(resp.contains("206 Partial Content"));
    assert!(resp.contains("Content-Range: bytes 2-5/16"));
    assert!(resp.ends_with("2345"));

    server.set_active_media(&url, WallpaperMediaKind::Video, WallpaperFitStyle::Fill);
    server.set_paused(true);
    let mut state_stream = TcpStream::connect(("127.0.0.1", server.port())).expect("connect state");
    state_stream
        .write_all(b"GET /state HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
        .expect("send state req");
    let mut state_resp = String::new();
    state_stream
        .read_to_string(&mut state_resp)
        .expect("read state resp");
    assert!(state_resp.contains(r#""active":true"#));
    assert!(state_resp.contains(r#""paused":true"#));
    assert!(state_resp.contains(r#""kind":"video""#));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn classifies_and_deduplicates_multimonitor_taskbar_hwnds() {
    assert!(is_taskbar_tray_class("Shell_TrayWnd"));
    assert!(is_taskbar_tray_class("Shell_SecondaryTrayWnd"));
    assert!(!is_taskbar_tray_class("Progman"));
    assert!(!is_taskbar_tray_class("WorkerW"));
    assert!(!is_taskbar_tray_class(""));

    let mut hwnds = Vec::new();
    push_unique_hwnd(&mut hwnds, 0);
    push_unique_hwnd(&mut hwnds, 0x1001);
    push_unique_hwnd(&mut hwnds, 0x2002);
    push_unique_hwnd(&mut hwnds, 0x3003);
    push_unique_hwnd(&mut hwnds, 0x2002);
    push_unique_hwnd(&mut hwnds, 0);
    assert_eq!(hwnds, vec![0x1001, 0x2002, 0x3003]);
}
