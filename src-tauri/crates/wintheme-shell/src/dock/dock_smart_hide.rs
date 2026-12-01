use core::ffi::c_void;

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetCursorPos, GetForegroundWindow, GetWindowRect, IsIconic, IsWindowVisible,
};

const EDGE_REVEAL_BAND_PX: i32 = 56;
const NEAR_DOCK_LATERAL_PAD_PX: i32 = 48;
const DOCK_HIDE_SLIDE_PX: f32 = 88.0;

/// Computes cubic-eased slide geometry & opacity alpha for Dock reveal/hide animations.
pub fn compute_dock_slide_rects(
    back: RECT,
    front: RECT,
    dock_pos: u32,
    progress: f32,
) -> (RECT, RECT, u8) {
    let p = progress.clamp(0.0, 1.0);
    let eased = 1.0 - (1.0 - p).powi(3);
    let slide_px = ((1.0 - eased) * DOCK_HIDE_SLIDE_PX).round() as i32;
    let alpha = (eased * 255.0).round().clamp(0.0, 255.0) as u8;
    let (dx, dy) = match dock_pos {
        1 => (-slide_px, 0),
        2 => (slide_px, 0),
        _ => (0, slide_px),
    };
    (offset_rect(back, dx, dy), offset_rect(front, dx, dy), alpha)
}

#[inline]
fn offset_rect(r: RECT, dx: i32, dy: i32) -> RECT {
    RECT {
        left: r.left + dx,
        top: r.top + dy,
        right: r.right + dx,
        bottom: r.bottom + dy,
    }
}

/// Pure visibility policy combining Auto-Hide, Smart Hide, edge hover reveal, and foreground overlap.
pub fn evaluate_smart_hide_decision(
    auto_hide: bool,
    smart_hide: bool,
    cursor_near_edge: bool,
    cursor_in_dock: bool,
    fg_overlaps_dock: bool,
) -> bool {
    if !auto_hide && !smart_hide {
        return false;
    }
    if cursor_near_edge || cursor_in_dock {
        return false;
    }
    if auto_hide {
        return true;
    }
    fg_overlaps_dock
}

#[inline]
pub fn rects_intersect(a: RECT, b: RECT) -> bool {
    a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top
}

#[inline]
fn point_in_rect(pt: POINT, r: RECT) -> bool {
    pt.x >= r.left && pt.x < r.right && pt.y >= r.top && pt.y < r.bottom
}

/// Evaluates whether the Dock should temporarily hide under Auto-Hide or Smart Hide on Windows.
pub fn should_hide_dock_smart(
    mon: RECT,
    dock_rect: RECT,
    dock_pos: u32,
    auto_hide: bool,
    smart_hide: bool,
    currently_hidden: bool,
    self_hwnds: &[isize],
) -> bool {
    if !auto_hide && !smart_hide {
        return false;
    }

    let mut pt = POINT::default();
    let has_cursor = unsafe { GetCursorPos(&mut pt) }.is_ok();
    let (near_edge, in_dock) = if has_cursor {
        let edge = is_cursor_near_dock_edge(pt, mon, dock_rect, dock_pos);
        let inside = !currently_hidden && point_in_rect(pt, expanded_hover_rect(dock_rect, dock_pos));
        (edge, inside)
    } else {
        (false, false)
    };

    if near_edge || in_dock {
        return false;
    }
    if auto_hide {
        return true;
    }

    let fg_overlaps = foreground_window_overlaps_dock(dock_rect, self_hwnds);
    evaluate_smart_hide_decision(auto_hide, smart_hide, near_edge, in_dock, fg_overlaps)
}

/// Returns `true` when cursor enters the `EDGE_REVEAL_BAND_PX` trigger zone near the Dock's monitor edge.
pub fn is_cursor_near_dock_edge(pt: POINT, mon: RECT, dock_rect: RECT, dock_pos: u32) -> bool {
    match dock_pos {
        1 => {
            pt.x >= mon.left
                && pt.x < mon.left + EDGE_REVEAL_BAND_PX
                && pt.y >= dock_rect.top - NEAR_DOCK_LATERAL_PAD_PX
                && pt.y <= dock_rect.bottom + NEAR_DOCK_LATERAL_PAD_PX
        }
        2 => {
            pt.x <= mon.right
                && pt.x >= mon.right - EDGE_REVEAL_BAND_PX
                && pt.y >= dock_rect.top - NEAR_DOCK_LATERAL_PAD_PX
                && pt.y <= dock_rect.bottom + NEAR_DOCK_LATERAL_PAD_PX
        }
        _ => {
            pt.y <= mon.bottom
                && pt.y >= mon.bottom - EDGE_REVEAL_BAND_PX
                && pt.x >= dock_rect.left - NEAR_DOCK_LATERAL_PAD_PX
                && pt.x <= dock_rect.right + NEAR_DOCK_LATERAL_PAD_PX
        }
    }
}

fn expanded_hover_rect(r: RECT, dock_pos: u32) -> RECT {
    match dock_pos {
        1 => RECT {
            left: r.left - 16,
            top: r.top - 20,
            right: r.right + 36,
            bottom: r.bottom + 20,
        },
        2 => RECT {
            left: r.left - 36,
            top: r.top - 20,
            right: r.right + 16,
            bottom: r.bottom + 20,
        },
        _ => RECT {
            left: r.left - 20,
            top: r.top - 36,
            right: r.right + 20,
            bottom: r.bottom + 20,
        },
    }
}

fn foreground_window_overlaps_dock(dock_rect: RECT, self_hwnds: &[isize]) -> bool {
    if dock_rect.right <= dock_rect.left || dock_rect.bottom <= dock_rect.top {
        return false;
    }
    let fg = unsafe { GetForegroundWindow() };
    if fg.0.is_null() || self_hwnds.contains(&(fg.0 as isize)) {
        return false;
    }
    if !unsafe { IsWindowVisible(fg) }.as_bool() || unsafe { IsIconic(fg) }.as_bool() {
        return false;
    }
    if is_desktop_or_shell_class(fg) {
        return false;
    }
    let mut win_rect = RECT::default();
    let dwm_ok = unsafe {
        DwmGetWindowAttribute(
            fg,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&mut win_rect as *mut RECT).cast::<c_void>(),
            core::mem::size_of::<RECT>() as u32,
        )
    }
    .is_ok();
    if !dwm_ok && unsafe { GetWindowRect(fg, &mut win_rect) }.is_err() {
        return false;
    }
    rects_intersect(win_rect, dock_rect)
}

fn is_desktop_or_shell_class(hwnd: HWND) -> bool {
    let mut buf = [0u16; 64];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        return false;
    }
    let cls = String::from_utf16_lossy(&buf[..len as usize]);
    matches!(
        cls.as_str(),
        "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
    )
}
