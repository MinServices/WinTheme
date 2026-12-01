use core::ffi::c_void;

use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    SystemParametersInfoW, SPIF_SENDCHANGE, SPI_SETWORKAREA, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkAreaReservation {
    pub dock_position: u32, // 0=bottom, 1=left, 2=right
    pub dock_icon_size_px: i32,
    pub dock_reserved: bool,
    pub menubar_height_px: i32,
}

/// Computes the desktop work area `RECT` leaving room for active Top Menu Bar & non-auto-hide Dock.
pub fn compute_reserved_work_area(
    monitor_rect: RECT,
    spec: WorkAreaReservation,
) -> RECT {
    let mut out = monitor_rect;
    if spec.menubar_height_px > 0 {
        out.top = (out.top + spec.menubar_height_px).min(out.bottom - 200);
    }
    if !spec.dock_reserved {
        return out;
    }
    let dock_span = (spec.dock_icon_size_px + 26).clamp(52, 110);
    match spec.dock_position {
        1 => {
            out.left = (out.left + dock_span).min(out.right - 320);
        }
        2 => {
            out.right = (out.right - dock_span).max(out.left + 320);
        }
        _ => {
            out.bottom = (out.bottom - dock_span).max(out.top + 240);
        }
    }
    out
}

/// Queries the primary monitor physical bounds.
pub fn primary_monitor_rect() -> RECT {
    let hmon = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
    let mut mi = MONITORINFO {
        cbSize: core::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if unsafe { GetMonitorInfoW(hmon, &mut mi) }.as_bool() {
        mi.rcMonitor
    } else {
        RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        }
    }
}

/// Applies a new desktop work area rectangle if it differs from the previous value.
pub fn apply_work_area_rect(mut rect: RECT) {
    let _ = unsafe {
        SystemParametersInfoW(
            SPI_SETWORKAREA,
            0,
            Some((&mut rect as *mut RECT).cast::<c_void>()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(SPIF_SENDCHANGE.0),
        )
    };
}
