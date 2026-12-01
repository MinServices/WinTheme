use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetWindowLongW, GetWindowRect, IsIconic, IsWindow, IsWindowVisible,
    GWL_EXSTYLE, GWL_STYLE, WS_CAPTION, WS_CHILD, WS_EX_NOACTIVATE, WS_SYSMENU, WS_THICKFRAME,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WinThemeChromeKind {
    Ignore,
    BrowserSafeDwm,
    Win32Dialog,
    Win32Captioned,
}

const BROWSER_CUSTOM_FRAME_CLASSES: &[&str] = &[
    "Chrome_WidgetWin_1",
    "Chrome_WidgetWin_0",
    "MozillaWindowClass",
    "CefBrowserWindow",
    "CabinetWClass",
    "ApplicationFrameWindow",
];

fn is_fullscreen_borderless(hwnd: HWND, style: u32) -> bool {
    let has_caption = (style & WS_CAPTION.0) == WS_CAPTION.0;
    if has_caption {
        return false;
    }
    let mut wr = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut wr) }.is_err() {
        return false;
    }
    let mon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    let mut mi = MONITORINFO {
        cbSize: core::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !unsafe { GetMonitorInfoW(mon, &mut mi) }.as_bool() {
        return false;
    }
    wr.left <= mi.rcMonitor.left
        && wr.top <= mi.rcMonitor.top
        && wr.right >= mi.rcMonitor.right
        && wr.bottom >= mi.rcMonitor.bottom
}

pub fn classify_window(hwnd: HWND) -> WinThemeChromeKind {
    if hwnd.0.is_null()
        || !unsafe { IsWindow(hwnd) }.as_bool()
        || !unsafe { IsWindowVisible(hwnd) }.as_bool()
        || unsafe { IsIconic(hwnd) }.as_bool()
    {
        return WinThemeChromeKind::Ignore;
    }

    let style = unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as u32;
    if (style & WS_CHILD.0) != 0 {
        return WinThemeChromeKind::Ignore;
    }
    let ex_style = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
    if (ex_style & WS_EX_NOACTIVATE.0) != 0 || is_fullscreen_borderless(hwnd, style) {
        return WinThemeChromeKind::Ignore;
    }

    let mut cls = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, &mut cls) };
    if len <= 0 {
        return WinThemeChromeKind::Ignore;
    }
    let cls_name = String::from_utf16_lossy(&cls[..len as usize]);

    if BROWSER_CUSTOM_FRAME_CLASSES
        .iter()
        .any(|c| cls_name.eq_ignore_ascii_case(c))
    {
        return WinThemeChromeKind::BrowserSafeDwm;
    }

    if (style & WS_CAPTION.0) != WS_CAPTION.0 {
        return WinThemeChromeKind::Ignore;
    }

    if cls_name.eq_ignore_ascii_case("#32770") {
        return WinThemeChromeKind::Win32Dialog;
    }

    if (style & WS_SYSMENU.0) != 0 || (style & WS_THICKFRAME.0) != 0 {
        return WinThemeChromeKind::Win32Captioned;
    }

    WinThemeChromeKind::Ignore
}
