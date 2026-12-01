use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{DeleteDC, DeleteObject, SelectObject};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, DestroyIcon, ICONINFO};

use crate::taskbar_host::dock_icon_loader::{resolve_cached_hicon_bitmap, DockIconBitmap};
use crate::taskbar_host::tray_proxy::{NotifyIconData32, TrayEntry, TrayIconRegistry};

use super::bar_contrast::{
    compute_bgra_luma, parse_color_rgb_string, resolve_bar_use_light_ink,
};
use super::menubar_renderer::{
    create_premultiplied_dib, MenuBarD2dResources, MenuBarRenderParams, TopBarHitAction,
};
use super::system_sensors::TopBarSensors;

#[test]
fn d2d_menubar_renders_transparent_open_glass_and_tight_tray_alignment() {
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let d2d = MenuBarD2dResources::initialize().expect("D2D/DirectWrite init");

    let mut mask = vec![0xFFu8; 16 * 32 / 8];
    let mut xor = vec![0x00u8; 16 * 32 / 8];
    for row in 4..12 {
        mask[row * 2] = 0x0F;
        xor[row * 2] = 0xF0;
    }
    let mono_bits: Vec<u8> = mask.into_iter().chain(xor).collect();
    let hbm_mask = unsafe {
        windows::Win32::Graphics::Gdi::CreateBitmap(16, 32, 1, 1, Some(mono_bits.as_ptr().cast()))
    };
    let ii = ICONINFO {
        fIcon: true.into(),
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: hbm_mask,
        hbmColor: Default::default(),
    };
    let mono_icon = unsafe { CreateIconIndirect(&ii) }.expect("mono test icon");
    unsafe {
        let _ = DeleteObject(hbm_mask);
    }

    let cached_bmp = resolve_cached_hicon_bitmap("test-mono-tray", mono_icon)
        .expect("monochrome icon extraction");
    assert_eq!(cached_bmp.width, 16);
    assert_eq!(cached_bmp.height, 16);
    assert!(cached_bmp.premul_bgra.iter().skip(3).step_by(4).any(|&a| a > 0));

    let width = 1280i32;
    let height = 28i32;
    let (mem_dc, dib, old_bmp, bits_ptr, byte_len) =
        create_premultiplied_dib(width, height).expect("DIB creation");

    let sensors = TopBarSensors {
        clock_hhmm: "09:03".to_string(),
        battery_pct: None,
        ac_connected: true,
        volume_pct: Some(58),
        muted: false,
        foreground_app: "Browser".to_string(),
    };
    let tray = vec![TrayEntry {
        target_hwnd: 0x1234,
        uid: 1,
        callback_msg: 0x8001,
        hicon: mono_icon.0 as isize,
        icon_seq: 1,
        tip: "Audio".to_string(),
        hidden: false,
        version: 4,
        guid: [0u8; 16],
    }];

    let res = d2d.paint_into_dib(
        mem_dc,
        bits_ptr,
        byte_len,
        MenuBarRenderParams {
            hwnd: HWND::default(),
            dst_x: 0,
            dst_y: 0,
            width,
            height,
            is_dark: false,
            accent_colorref: 0x00D4_7800,
            hover_x: None,
            sensors: &sensors,
            app_icon: None,
            menu_titles: &[],
            tray_items: &tray,
            show_window_controls: false,
            target_is_zoomed: false,
        },
    );

    let slice = unsafe { core::slice::from_raw_parts(bits_ptr.cast::<u8>(), byte_len) };
    // Center empty region of bar must stay alpha=0 so HostBackdropBrush glass is never double-fogged.
    let mid_off = ((14 * width as usize) + (width as usize / 2)) * 4;
    assert_eq!(slice[mid_off + 3], 0);
    assert!(res.painted_pixels > 400);

    // No fake hardcoded menu headers may appear when foreground app has no real menus.
    assert!(!res
        .hit_boxes
        .iter()
        .any(|hb| matches!(hb.action, TopBarHitAction::RealMenuHeader(_))));
    let tray_hits: Vec<_> = res
        .hit_boxes
        .iter()
        .filter(|hb| matches!(hb.action, TopBarHitAction::TrayIcon(_)))
        .collect();
    assert_eq!(tray_hits.len(), 1);
    assert!(res.status_cluster_left - tray_hits[0].right <= 18);

    // Every composited pixel must satisfy premultiplied BGRA invariant for UpdateLayeredWindow.
    assert!(slice
        .chunks_exact(4)
        .all(|px| px[0] <= px[3] && px[1] <= px[3] && px[2] <= px[3]));
    assert!(slice.chunks_exact(4).any(|px| px[3] >= 180));

    unsafe {
        let _ = SelectObject(mem_dc, old_bmp);
        let _ = DeleteObject(dib);
        let _ = DeleteDC(mem_dc);
        let _ = DestroyIcon(mono_icon);
        CoUninitialize();
    }
}

#[test]
fn d2d_menubar_renders_real_app_menu_headers_and_action_hit_boxes() {
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let d2d = MenuBarD2dResources::initialize().expect("D2D/DirectWrite init");
    let width = 1280i32;
    let height = 28i32;
    let (mem_dc, dib, old_bmp, bits_ptr, byte_len) =
        create_premultiplied_dib(width, height).expect("DIB creation");

    let sensors = TopBarSensors {
        clock_hhmm: "10:15".to_string(),
        battery_pct: Some(85),
        ac_connected: true,
        volume_pct: Some(70),
        muted: false,
        foreground_app: "Notepad".to_string(),
    };
    let titles = vec!["File".to_string(), "Edit".to_string(), "View".to_string()];
    let mut app_px = vec![0u8; 4 * 4 * 4];
    for px in app_px.chunks_exact_mut(4) {
        px[0] = 240;
        px[1] = 150;
        px[2] = 40;
        px[3] = 250;
    }
    let app_bmp = DockIconBitmap {
        width: 4,
        height: 4,
        premul_bgra: app_px,
    };

    let res = d2d.paint_into_dib(
        mem_dc,
        bits_ptr,
        byte_len,
        MenuBarRenderParams {
            hwnd: HWND::default(),
            dst_x: 0,
            dst_y: 0,
            width,
            height,
            is_dark: true,
            accent_colorref: 0x00D4_7800,
            hover_x: None,
            sensors: &sensors,
            app_icon: Some(&app_bmp),
            menu_titles: &titles,
            tray_items: &[],
            show_window_controls: true,
            target_is_zoomed: false,
        },
    );

    let brand_box = res
        .hit_boxes
        .iter()
        .find(|hb| matches!(hb.action, TopBarHitAction::SystemLogo))
        .expect("SystemLogo box");
    let app_box = res
        .hit_boxes
        .iter()
        .find(|hb| matches!(hb.action, TopBarHitAction::ActiveAppWindowMenu))
        .expect("ActiveAppWindowMenu box");
    let real_headers: Vec<_> = res
        .hit_boxes
        .iter()
        .filter_map(|hb| match hb.action {
            TopBarHitAction::RealMenuHeader(i) => Some((i, hb.left, hb.right)),
            _ => None,
        })
        .collect();
    assert_eq!(real_headers.len(), 3);
    assert_eq!(real_headers[0].0, 0);
    assert_eq!(real_headers[1].0, 1);
    assert_eq!(real_headers[2].0, 2);
    assert!(real_headers[0].1 < real_headers[1].1 && real_headers[1].1 < real_headers[2].1);

    let min_box = res
        .hit_boxes
        .iter()
        .find(|hb| matches!(hb.action, TopBarHitAction::WindowMinimize))
        .expect("WindowMinimize box");
    let max_box = res
        .hit_boxes
        .iter()
        .find(|hb| matches!(hb.action, TopBarHitAction::WindowFullscreen))
        .expect("WindowFullscreen box");
    let close_box = res
        .hit_boxes
        .iter()
        .find(|hb| matches!(hb.action, TopBarHitAction::WindowClose))
        .expect("WindowClose box");
    let status_box = res
        .hit_boxes
        .iter()
        .find(|hb| matches!(hb.action, TopBarHitAction::StatusFlyout))
        .expect("StatusFlyout box");

    // 3 window controls sit on the left side next to the application name.
    assert!(brand_box.right < min_box.left);
    assert!(min_box.right < max_box.left && max_box.right < close_box.left);
    assert!(close_box.right < app_box.left);
    assert!(app_box.right <= real_headers[0].1);
    assert!(real_headers[2].2 < status_box.left);
    assert_eq!(status_box.right, width - 8);

    let slice = unsafe { core::slice::from_raw_parts(bits_ptr.cast::<u8>(), byte_len) };
    let logo_x = (app_box.left + 8) as usize;
    let logo_mid = ((14 * width as usize) + logo_x) * 4;
    assert_eq!(slice[logo_mid + 3], 250);
    assert_eq!(slice[logo_mid], 240);

    unsafe {
        let _ = SelectObject(mem_dc, old_bmp);
        let _ = DeleteObject(dib);
        let _ = DeleteDC(mem_dc);
        CoUninitialize();
    }
}

#[test]
fn desktop_mode_hides_window_controls_and_flushes_status_right() {
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let d2d = MenuBarD2dResources::initialize().expect("D2D/DirectWrite init");
    let width = 1280i32;
    let height = 28i32;
    let (mem_dc, dib, old_bmp, bits_ptr, byte_len) =
        create_premultiplied_dib(width, height).expect("DIB creation");

    let sensors = TopBarSensors {
        clock_hhmm: "10:25".to_string(),
        battery_pct: None,
        ac_connected: true,
        volume_pct: Some(58),
        muted: false,
        foreground_app: "Desktop".to_string(),
    };

    let res = d2d.paint_into_dib(
        mem_dc,
        bits_ptr,
        byte_len,
        MenuBarRenderParams {
            hwnd: HWND::default(),
            dst_x: 0,
            dst_y: 0,
            width,
            height,
            is_dark: false,
            accent_colorref: 0x00D4_7800,
            hover_x: None,
            sensors: &sensors,
            app_icon: None,
            menu_titles: &[],
            tray_items: &[],
            show_window_controls: false,
            target_is_zoomed: false,
        },
    );

    assert!(!res
        .hit_boxes
        .iter()
        .any(|hb| matches!(
            hb.action,
            TopBarHitAction::WindowMinimize
                | TopBarHitAction::WindowFullscreen
                | TopBarHitAction::WindowClose
        )));
    let app_box = res
        .hit_boxes
        .iter()
        .find(|hb| matches!(hb.action, TopBarHitAction::ActiveAppWindowMenu))
        .expect("Desktop ActiveAppWindowMenu box");
    assert!(app_box.left <= 40);
    let status_box = res
        .hit_boxes
        .iter()
        .find(|hb| matches!(hb.action, TopBarHitAction::StatusFlyout))
        .expect("StatusFlyout box");
    assert_eq!(status_box.right, width - 8);

    // Status pill backing should remain crisp milky white even in dark-ink milky bar mode.
    let slice = unsafe { core::slice::from_raw_parts(bits_ptr.cast::<u8>(), byte_len) };
    let pill_px = ((6 * width as usize) + (status_box.left as usize + 6)) * 4;
    assert!(slice[pill_px + 3] >= 150, "status pill alpha={}", slice[pill_px + 3]);

    unsafe {
        let _ = SelectObject(mem_dc, old_bmp);
        let _ = DeleteObject(dib);
        let _ = DeleteDC(mem_dc);
        CoUninitialize();
    }
}

#[test]
fn bar_contrast_luminance_and_hysteresis_cover_dark_bloom_and_bright_wallpapers() {
    // Dark royal blue (Windows 11 Bloom-like): B=120, G=35, R=10 -> luma < 0.20
    let bloom_bgra = [120u8, 35, 10, 255, 110, 30, 8, 255];
    assert!(compute_bgra_luma(&bloom_bgra) < 0.20);

    // Bright pastel sky: B=250, G=240, R=225 -> luma > 0.90
    let bright_bgra = [250u8, 240, 225, 255];
    assert!(compute_bgra_luma(&bright_bgra) > 0.90);

    assert!(parse_color_rgb_string("15 23 42").is_some_and(|v| v < 0.15));
    assert!(parse_color_rgb_string("245 248 255").is_some_and(|v| v > 0.95));
    assert!(parse_color_rgb_string("bad").is_none());

    // System Dark always forces light ink even over bright wallpaper.
    assert!(resolve_bar_use_light_ink(true, Some(0.95), false));
    // Light Mode over dark/blue Bloom wallpaper flips bar to smoked dark + white ink!
    assert!(resolve_bar_use_light_ink(false, Some(0.14), false));
    // Medium slate in hysteresis band preserves prior light-ink decision to prevent flicker.
    assert!(resolve_bar_use_light_ink(false, Some(0.52), true));
    assert!(!resolve_bar_use_light_ink(false, Some(0.52), false));
    // Genuinely bright wallpaper uses dark obsidian ink over high-opacity milky white frost.
    assert!(!resolve_bar_use_light_ink(false, Some(0.80), true));
}

#[test]
fn tray_registry_upserts_modify_packets_and_increments_revision() {
    let mut reg = TrayIconRegistry::default();
    let pkt = NotifyIconData32 {
        cb_size: core::mem::size_of::<NotifyIconData32>() as u32,
        hwnd: 0x4444,
        u_id: 9,
        u_flags: windows::Win32::UI::Shell::NIF_ICON.0,
        u_callback_message: 0,
        h_icon: 0x1234,
        sz_tip: [0u16; 128],
        dw_state: 0,
        dw_state_mask: 0,
        sz_info: [0u16; 256],
        u_version: 4,
        sz_info_title: [0u16; 64],
        dw_info_flags: 0,
        guid_item: [0u8; 16],
        h_balloon_icon: 0,
    };
    let applied = reg.apply_packet(windows::Win32::UI::Shell::NIM_MODIFY.0, &pkt);
    assert!(applied);
    assert_eq!(reg.revision, 1);
    assert_eq!(reg.entries.len(), 1);
    assert_eq!(reg.entries[0].icon_seq, 1);
}
