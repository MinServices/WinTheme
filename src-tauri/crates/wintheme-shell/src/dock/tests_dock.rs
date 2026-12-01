use std::sync::Arc;

use windows::Win32::Foundation::RECT;

use crate::taskbar_host::dock_icon_loader::DockIconBitmap;
use crate::taskbar_host::pinned_apps::DockAppItem;

use super::dock_renderer::{composite_dock_chrome_pixels, compute_dock_layout};

#[test]
fn dock_layout_centers_horizontally_on_bottom_and_magnifies_hover_slot() {
    let mon = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };
    let rest = compute_dock_layout(mon, 0, 46, 7, None, true);
    assert_eq!(rest.slots.len(), 7);
    let center_slot_x = (rest.bounds.left + rest.slots[3].x + rest.slots[3].size / 2) as f32;

    let geom = compute_dock_layout(mon, 0, 46, 7, Some(center_slot_x), true);
    assert_eq!(geom.slots.len(), 7);
    assert!(geom.slots[3].size > geom.slots[2].size);
    assert!(geom.slots[2].size > geom.slots[1].size);
    assert!(geom.slots[1].size > geom.slots[0].size);
    assert_eq!(geom.slots[0].size, 46);
    assert_eq!(geom.slots[2].size, geom.slots[4].size);

    let backdrop_top_in_front = geom.backdrop_bounds.top - geom.bounds.top;
    assert!(backdrop_top_in_front > 0);
    assert!(geom.slots[3].y < backdrop_top_in_front);
    assert!(geom.backdrop_bounds.bottom <= 1080 - 10);
    assert!(geom.bounds.left > 0 && geom.bounds.right < 1920);
}

#[test]
fn dock_chrome_buffer_renders_indicator_dots_and_transparent_headroom() {
    let items = vec![
        DockAppItem {
            key: "app:notepad.exe".to_string(),
            title: "Notepad".to_string(),
            launch_path: None,
            hwnds: vec![0x1010],
            icon_bitmap: None,
            is_pinned: false,
            is_active: true,
        },
        DockAppItem {
            key: "app:calc.exe".to_string(),
            title: "Calc".to_string(),
            launch_path: None,
            hwnds: Vec::new(),
            icon_bitmap: None,
            is_pinned: false,
            is_active: false,
        },
    ];
    let mon = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };
    let geom = compute_dock_layout(mon, 0, 46, 2, None, true);
    let w = (geom.bounds.right - geom.bounds.left) as usize;
    let h = (geom.bounds.bottom - geom.bounds.top) as usize;
    let pixels = composite_dock_chrome_pixels(
        geom.bounds,
        geom.backdrop_bounds,
        geom.corner_radius,
        true,
        60,
        0x00D4_7800,
        &items,
        &geom.slots,
        0,
    );
    assert_eq!(pixels.len(), w * h * 4);
    assert!(pixels.iter().skip(3).step_by(4).any(|&a| a >= 240));

    // Unoccupied headroom above backdrop remains click-through (alpha == 0).
    let head_x = (geom.slots[0].x + geom.slots[0].size / 2) as usize;
    assert_eq!(pixels[(2 * w + head_x) * 4 + 3], 0);

    // Gap between icons inside rounded backdrop maintains A >= 1 hit-floor for smooth sweep.
    let gap_x = (geom.slots[0].x + geom.slots[0].size + 5) as usize;
    let body_y = (geom.backdrop_bounds.top - geom.bounds.top + 30) as usize;
    assert!(pixels[(body_y * w + gap_x) * 4 + 3] >= 1);
}

#[test]
fn blits_premultiplied_icon_bitmap_centered_and_smoothly() {
    let mut src_px = vec![0u8; 4 * 4 * 4];
    for px in src_px.chunks_exact_mut(4) {
        px[0] = 200;
        px[1] = 120;
        px[2] = 40;
        px[3] = 220;
    }
    let bmp = Arc::new(DockIconBitmap {
        width: 4,
        height: 4,
        premul_bgra: src_px,
    });
    let items = vec![DockAppItem {
        key: "pin:explorer".to_string(),
        title: "Explorer".to_string(),
        launch_path: None,
        hwnds: Vec::new(),
        icon_bitmap: Some(bmp),
        is_pinned: true,
        is_active: false,
    }];
    let mon = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };
    let geom = compute_dock_layout(mon, 0, 46, 1, None, false);
    let w = (geom.bounds.right - geom.bounds.left) as usize;
    let pixels = composite_dock_chrome_pixels(
        geom.bounds,
        geom.backdrop_bounds,
        geom.corner_radius,
        false,
        60,
        0x00D4_7800,
        &items,
        &geom.slots,
        0,
    );
    let cx = (geom.slots[0].x + geom.slots[0].size / 2) as usize;
    let cy = (geom.slots[0].y + geom.slots[0].size / 2) as usize;
    let off = (cy * w + cx) * 4;
    assert_eq!(pixels[off + 3], 220);
    assert_eq!(pixels[off], 200);
}
