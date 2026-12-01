use core::ffi::c_void;
use std::sync::OnceLock;

use windows::core::{HRESULT, PCWSTR};
use windows::Win32::Foundation::{BOOL, COLORREF, HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreatePen, CreateSolidBrush, DeleteObject, Ellipse, GetMonitorInfoW, GetWindowDC, LineTo,
    MonitorFromPoint, MonitorFromWindow, MoveToEx, RedrawWindow, ReleaseDC, RoundRect,
    SelectObject, HDC, HGDIOBJ, MONITORINFO, MONITOR_DEFAULTTOPRIMARY, MONITOR_DEFAULTTONEAREST,
    PS_SOLID, RDW_FRAME, RDW_INVALIDATE,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, DefWindowProcW, GetClassNameW, GetPropW, GetSystemMetrics,
    GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindow, IsZoomed,
    PostMessageW, RemovePropW, SetPropW, SetWindowLongPtrW, SetWindowPos, GWLP_WNDPROC, HTCLOSE,
    HTMAXBUTTON, HTMINBUTTON, MINMAXINFO, SC_CLOSE, SC_MAXIMIZE, SC_MINIMIZE, SC_RESTORE,
    SM_CYCAPTION, SM_CYFRAME, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, WM_GETMINMAXINFO, WM_NCACTIVATE, WM_NCDESTROY, WM_NCHITTEST, WM_NCLBUTTONUP,
    WM_NCPAINT, WM_SYSCOMMAND,
};
use wintheme_ipc::shm_contract::WinThemeHookMap;

use crate::chrome_classifier::WinThemeChromeKind;
use crate::dialog_theme::apply_dialog_tree_theme;

type DwmSetWindowAttributeFn = unsafe extern "system" fn(HWND, u32, *const c_void, u32) -> HRESULT;
type RawWndProc = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
const DWMWA_BORDER_COLOR: u32 = 34;
const DWMWA_CAPTION_COLOR: u32 = 35;
const DWMWA_TEXT_COLOR: u32 = 36;
const DWMWA_SYSTEMBACKDROP_TYPE: u32 = 38;
const DWM_COLOR_NONE: u32 = 0xFFFF_FFFE;
const DWM_COLOR_DEFAULT: u32 = 0xFFFF_FFFF;

// UTF-16 "WinThemeChromeState\0" stored inline to avoid any ComCtl32 v6 (GetWindowSubclass) dependency.
const SUBCLASS_PROP_UTF16: [u16; 20] = [
    b'W' as u16, b'i' as u16, b'n' as u16, b'T' as u16, b'h' as u16, b'e' as u16, b'm' as u16,
    b'e' as u16, b'C' as u16, b'h' as u16, b'r' as u16, b'o' as u16, b'm' as u16, b'e' as u16,
    b'S' as u16, b't' as u16, b'a' as u16, b't' as u16, b'e' as u16, 0,
];

#[inline]
fn state_prop_name() -> PCWSTR {
    PCWSTR(SUBCLASS_PROP_UTF16.as_ptr())
}

#[derive(Clone, Copy)]
struct SubclassWindowState {
    prev_proc_raw: isize,
    detached: bool,
    is_dark: u32,
    workarea_top_px: i32,
    workarea_bottom_px: i32,
    workarea_left_px: i32,
    workarea_right_px: i32,
    hover_button: u8,
}

fn resolve_dwm_set_attr() -> Option<DwmSetWindowAttributeFn> {
    static FN_PTR: OnceLock<usize> = OnceLock::new();
    let raw = *FN_PTR.get_or_init(|| unsafe {
        let dll: Vec<u16> = "dwmapi.dll\0".encode_utf16().collect();
        let hmod = GetModuleHandleW(PCWSTR(dll.as_ptr()))
            .or_else(|_| LoadLibraryW(PCWSTR(dll.as_ptr())));
        match hmod {
            Ok(m) => GetProcAddress(m, windows::core::s!("DwmSetWindowAttribute"))
                .map(|p| p as usize)
                .unwrap_or(0),
            Err(_) => 0,
        }
    });
    if raw == 0 {
        None
    } else {
        Some(unsafe { core::mem::transmute::<usize, DwmSetWindowAttributeFn>(raw) })
    }
}

#[inline]
fn rgb(r: u8, g: u8, b: u8) -> u32 {
    u32::from(r) | (u32::from(g) << 8) | (u32::from(b) << 16)
}

#[inline]
fn blend_colorref(base: u32, accent: u32, accent_pct: u32) -> u32 {
    if accent == 0 {
        return base;
    }
    let pct = accent_pct.min(100);
    let inv = 100 - pct;
    let br = base & 0xFF;
    let bg = (base >> 8) & 0xFF;
    let bb = (base >> 16) & 0xFF;
    let ar = accent & 0xFF;
    let ag = (accent >> 8) & 0xFF;
    let ab = (accent >> 16) & 0xFF;
    let r = ((br * inv + ar * pct) / 100).min(255) as u8;
    let g = ((bg * inv + ag * pct) / 100).min(255) as u8;
    let b = ((bb * inv + ab * pct) / 100).min(255) as u8;
    rgb(r, g, b)
}

unsafe fn set_dwm_u32(func: DwmSetWindowAttributeFn, hwnd: HWND, attr: u32, val: u32) {
    let _ = func(hwnd, attr, (&val as *const u32).cast::<c_void>(), 4);
}

fn traffic_dot_centers(start_x: i32, cy: i32) -> [POINT; 3] {
    [
        POINT { x: start_x + 8, y: cy },
        POINT { x: start_x + 28, y: cy },
        POINT { x: start_x + 48, y: cy },
    ]
}

fn hit_test_traffic_dot(hwnd: HWND, screen_x: i32, screen_y: i32) -> u8 {
    let mut wr = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut wr) }.is_err() {
        return 0;
    }
    let rel_x = screen_x - wr.left;
    let rel_y = screen_y - wr.top;
    let cap_h = unsafe { GetSystemMetrics(SM_CYCAPTION) + GetSystemMetrics(SM_CYFRAME) + 2 };
    if rel_y < 2 || rel_y > cap_h {
        return 0;
    }
    let centers = traffic_dot_centers(14, cap_h / 2);
    for (idx, pt) in centers.iter().enumerate() {
        let dx = rel_x - pt.x;
        let dy = rel_y - pt.y;
        if dx * dx + dy * dy <= 81 {
            return (idx + 1) as u8;
        }
    }
    0
}

unsafe fn paint_circle(hdc: HDC, cx: i32, cy: i32, r: i32, fill: u32, rim: u32) {
    let br = CreateSolidBrush(COLORREF(fill));
    let pen = CreatePen(PS_SOLID, 1, COLORREF(rim));
    let old_br: HGDIOBJ = SelectObject(hdc, br);
    let old_pen: HGDIOBJ = SelectObject(hdc, pen);
    let _ = Ellipse(hdc, cx - r, cy - r, cx + r, cy + r);
    let _ = SelectObject(hdc, old_br);
    let _ = SelectObject(hdc, old_pen);
    let _ = DeleteObject(br);
    let _ = DeleteObject(pen);
}

unsafe fn paint_traffic_capsule(hwnd: HWND, st: &SubclassWindowState) {
    if IsIconic(hwnd).as_bool() {
        return;
    }
    let mut wr = RECT::default();
    if GetWindowRect(hwnd, &mut wr).is_err() {
        return;
    }
    let w = wr.right - wr.left;
    let cap_h = GetSystemMetrics(SM_CYCAPTION) + GetSystemMetrics(SM_CYFRAME) + 2;
    if w < 160 || cap_h < 18 {
        return;
    }
    let hdc = GetWindowDC(hwnd);
    if hdc.is_invalid() {
        return;
    }
    let bg = if st.is_dark != 0 { rgb(28, 32, 42) } else { rgb(242, 245, 250) };
    let border = if st.is_dark != 0 { rgb(64, 72, 92) } else { rgb(205, 212, 224) };
    let pill_br = CreateSolidBrush(COLORREF(bg));
    let pill_pen = CreatePen(PS_SOLID, 1, COLORREF(border));
    let old_br = SelectObject(hdc, pill_br);
    let old_pen = SelectObject(hdc, pill_pen);
    let cy = cap_h / 2;
    let _ = RoundRect(hdc, 10, cy - 10, 74, cy + 10, 18, 18);
    let _ = SelectObject(hdc, old_br);
    let _ = SelectObject(hdc, old_pen);
    let _ = DeleteObject(pill_br);
    let _ = DeleteObject(pill_pen);

    let centers = traffic_dot_centers(14, cy);
    paint_circle(
        hdc,
        centers[0].x,
        centers[0].y,
        6,
        if st.hover_button == 1 { rgb(255, 118, 110) } else { rgb(255, 95, 87) },
        rgb(215, 62, 54),
    );
    paint_traffic_glyph(hdc, centers[0].x, centers[0].y, 1, rgb(92, 16, 12));

    paint_circle(
        hdc,
        centers[1].x,
        centers[1].y,
        6,
        if st.hover_button == 2 { rgb(255, 206, 82) } else { rgb(254, 188, 46) },
        rgb(212, 150, 26),
    );
    paint_traffic_glyph(hdc, centers[1].x, centers[1].y, 2, rgb(98, 66, 6));

    paint_circle(
        hdc,
        centers[2].x,
        centers[2].y,
        6,
        if st.hover_button == 3 { rgb(68, 224, 92) } else { rgb(40, 200, 64) },
        rgb(24, 160, 44),
    );
    paint_traffic_glyph(hdc, centers[2].x, centers[2].y, 3, rgb(12, 74, 22));
    let _ = ReleaseDC(hwnd, hdc);
}

unsafe fn paint_traffic_glyph(hdc: HDC, cx: i32, cy: i32, kind: u8, color: u32) {
    let pen = CreatePen(PS_SOLID, 1, COLORREF(color));
    let old = SelectObject(hdc, pen);
    match kind {
        1 => {
            let _ = MoveToEx(hdc, cx - 2, cy - 2, None);
            let _ = LineTo(hdc, cx + 3, cy + 3);
            let _ = MoveToEx(hdc, cx + 2, cy - 2, None);
            let _ = LineTo(hdc, cx - 3, cy + 3);
        }
        2 => {
            let _ = MoveToEx(hdc, cx - 3, cy, None);
            let _ = LineTo(hdc, cx + 4, cy);
        }
        _ => {
            let _ = MoveToEx(hdc, cx - 2, cy + 2, None);
            let _ = LineTo(hdc, cx + 3, cy - 3);
            let _ = MoveToEx(hdc, cx, cy - 2, None);
            let _ = LineTo(hdc, cx + 3, cy - 2);
            let _ = LineTo(hdc, cx + 3, cy + 1);
            let _ = MoveToEx(hdc, cx - 2, cy, None);
            let _ = LineTo(hdc, cx - 2, cy + 3);
            let _ = LineTo(hdc, cx + 1, cy + 3);
        }
    }
    let _ = SelectObject(hdc, old);
    let _ = DeleteObject(pen);
}

unsafe fn clamp_maximize_bounds(hwnd: HWND, mmi: *mut MINMAXINFO, st: &SubclassWindowState) {
    if mmi.is_null() || st.workarea_bottom_px <= st.workarea_top_px {
        return;
    }
    let target_mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
    let primary_mon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
    if target_mon != primary_mon {
        return;
    }
    let mut mi = MONITORINFO {
        cbSize: core::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !GetMonitorInfoW(target_mon, &mut mi).as_bool() {
        return;
    }
    let avail_w = st.workarea_right_px - st.workarea_left_px;
    let avail_h = st.workarea_bottom_px - st.workarea_top_px;
    if avail_w <= 200 || avail_h <= 200 {
        return;
    }
    (*mmi).ptMaxPosition.x = st.workarea_left_px - mi.rcMonitor.left;
    (*mmi).ptMaxPosition.y = st.workarea_top_px - mi.rcMonitor.top;
    (*mmi).ptMaxSize.x = avail_w;
    (*mmi).ptMaxSize.y = avail_h;
}

#[inline]
fn self_wnd_proc_raw() -> isize {
    chrome_wnd_proc as *const () as usize as isize
}

#[inline]
unsafe fn get_wnd_proc_raw(hwnd: HWND) -> isize {
    GetWindowLongPtrW(hwnd, GWLP_WNDPROC) as isize
}

#[inline]
unsafe fn set_wnd_proc_raw(hwnd: HWND, proc_raw: isize) -> isize {
    #[cfg(target_pointer_width = "64")]
    {
        SetWindowLongPtrW(hwnd, GWLP_WNDPROC, proc_raw)
    }
    #[cfg(target_pointer_width = "32")]
    {
        SetWindowLongPtrW(hwnd, GWLP_WNDPROC, proc_raw as i32) as isize
    }
}

unsafe fn call_prev_wnd_proc(
    prev_raw: isize,
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if prev_raw == 0 {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let prev: RawWndProc = core::mem::transmute(prev_raw as usize);
    CallWindowProcW(Some(prev), hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn chrome_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let prop_val = GetPropW(hwnd, state_prop_name());
    let ptr = prop_val.0 as *mut SubclassWindowState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }

    let st = &mut *ptr;
    let prev_raw = st.prev_proc_raw;

    if msg == WM_NCDESTROY {
        let _ = RemovePropW(hwnd, state_prop_name());
        if get_wnd_proc_raw(hwnd) == self_wnd_proc_raw() && prev_raw != 0 {
            let _ = set_wnd_proc_raw(hwnd, prev_raw);
        }
        drop(Box::from_raw(ptr));
        return call_prev_wnd_proc(prev_raw, hwnd, msg, wparam, lparam);
    }

    if st.detached {
        return call_prev_wnd_proc(prev_raw, hwnd, msg, wparam, lparam);
    }

    match msg {
        WM_NCHITTEST => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let btn = hit_test_traffic_dot(hwnd, x, y);
            if btn != st.hover_button {
                st.hover_button = btn;
                paint_traffic_capsule(hwnd, st);
            }
            match btn {
                1 => return LRESULT(HTCLOSE as isize),
                2 => return LRESULT(HTMINBUTTON as isize),
                3 => return LRESULT(HTMAXBUTTON as isize),
                _ => {}
            }
        }
        WM_NCLBUTTONUP => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            match hit_test_traffic_dot(hwnd, x, y) {
                1 => {
                    let _ = PostMessageW(hwnd, WM_SYSCOMMAND, WPARAM(SC_CLOSE as usize), LPARAM(0));
                    return LRESULT(0);
                }
                2 => {
                    let _ = PostMessageW(hwnd, WM_SYSCOMMAND, WPARAM(SC_MINIMIZE as usize), LPARAM(0));
                    return LRESULT(0);
                }
                3 => {
                    let cmd = if IsZoomed(hwnd).as_bool() { SC_RESTORE } else { SC_MAXIMIZE };
                    let _ = PostMessageW(hwnd, WM_SYSCOMMAND, WPARAM(cmd as usize), LPARAM(0));
                    return LRESULT(0);
                }
                _ => {}
            }
        }
        WM_NCPAINT | WM_NCACTIVATE => {
            let res = call_prev_wnd_proc(prev_raw, hwnd, msg, wparam, lparam);
            paint_traffic_capsule(hwnd, st);
            return res;
        }
        WM_GETMINMAXINFO => {
            let res = call_prev_wnd_proc(prev_raw, hwnd, msg, wparam, lparam);
            clamp_maximize_bounds(hwnd, lparam.0 as *mut MINMAXINFO, st);
            return res;
        }
        _ => {}
    }
    call_prev_wnd_proc(prev_raw, hwnd, msg, wparam, lparam)
}

unsafe fn apply_dwm_chrome(hwnd: HWND, kind: WinThemeChromeKind, map: &WinThemeHookMap) {
    let Some(func) = resolve_dwm_set_attr() else {
        return;
    };
    let dark = BOOL::from(map.is_dark != 0);
    let _ = func(
        hwnd,
        DWMWA_USE_IMMERSIVE_DARK_MODE,
        (&dark as *const BOOL).cast::<c_void>(),
        core::mem::size_of::<BOOL>() as u32,
    );
    let corner = if map.rounded_corners != 0 { 2u32 } else { 0u32 };
    set_dwm_u32(func, hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, corner);

    let glass = map.refraction_strength > 0;
    let base_border = match (glass, map.is_dark != 0) {
        (true, true) => rgb(110, 162, 224),
        (true, false) => rgb(82, 142, 218),
        (false, true) => rgb(74, 86, 110),
        (false, false) => rgb(200, 212, 230),
    };
    let border = if glass {
        blend_colorref(base_border, map.accent_colorref, 48)
    } else {
        base_border
    };
    set_dwm_u32(func, hwnd, DWMWA_BORDER_COLOR, border);
    let backdrop = if glass { 3u32 } else { 0u32 };
    set_dwm_u32(func, hwnd, DWMWA_SYSTEMBACKDROP_TYPE, backdrop);

    if matches!(kind, WinThemeChromeKind::Win32Captioned | WinThemeChromeKind::Win32Dialog) {
        // DWM_COLOR_NONE lets Acrylic backdrop render on titlebar instead of an opaque fill.
        let caption = if glass {
            DWM_COLOR_NONE
        } else if map.is_dark != 0 {
            rgb(24, 28, 38)
        } else {
            rgb(238, 243, 250)
        };
        let text = if map.is_dark != 0 { rgb(242, 246, 255) } else { rgb(20, 24, 34) };
        set_dwm_u32(func, hwnd, DWMWA_CAPTION_COLOR, caption);
        set_dwm_u32(func, hwnd, DWMWA_TEXT_COLOR, text);
    }
}

pub fn apply_window_chrome(hwnd: HWND, kind: WinThemeChromeKind, map: &WinThemeHookMap) {
    if hwnd.0.is_null() || kind == WinThemeChromeKind::Ignore {
        return;
    }
    unsafe { apply_dwm_chrome(hwnd, kind, map) };

    if kind == WinThemeChromeKind::Win32Dialog {
        apply_dialog_tree_theme(hwnd, map.dialog_theming != 0, map.is_dark != 0);
        return;
    }
    if kind != WinThemeChromeKind::Win32Captioned {
        return;
    }

    let owner_tid = unsafe { GetWindowThreadProcessId(hwnd, None) };
    if owner_tid != unsafe { GetCurrentThreadId() } {
        return;
    }

    let prop_val = unsafe { GetPropW(hwnd, state_prop_name()) };
    if !prop_val.0.is_null() {
        let st = unsafe { &mut *(prop_val.0 as *mut SubclassWindowState) };
        st.detached = false;
        st.is_dark = map.is_dark;
        st.workarea_top_px = map.workarea_top_px;
        st.workarea_bottom_px = map.workarea_bottom_px;
        st.workarea_left_px = map.workarea_left_px;
        st.workarea_right_px = map.workarea_right_px;
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
            let _ = RedrawWindow(hwnd, None, None, RDW_FRAME | RDW_INVALIDATE);
        }
        return;
    }

    let prev_raw = unsafe { get_wnd_proc_raw(hwnd) };
    let self_raw = self_wnd_proc_raw();
    if prev_raw == 0 || prev_raw == self_raw {
        return;
    }

    let boxed = Box::new(SubclassWindowState {
        prev_proc_raw: prev_raw,
        detached: false,
        is_dark: map.is_dark,
        workarea_top_px: map.workarea_top_px,
        workarea_bottom_px: map.workarea_bottom_px,
        workarea_left_px: map.workarea_left_px,
        workarea_right_px: map.workarea_right_px,
        hover_button: 0,
    });
    let raw = Box::into_raw(boxed);
    if unsafe { SetPropW(hwnd, state_prop_name(), HANDLE(raw.cast())) }.is_err() {
        unsafe { drop(Box::from_raw(raw)) };
        return;
    }

    let actual_prev = unsafe { set_wnd_proc_raw(hwnd, self_raw) };
    if actual_prev == 0 {
        let _ = unsafe { RemovePropW(hwnd, state_prop_name()) };
        unsafe { drop(Box::from_raw(raw)) };
        return;
    }
    unsafe {
        (*raw).prev_proc_raw = actual_prev;
        let _ = SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
}

pub fn revert_window_chrome(hwnd: HWND) {
    if hwnd.0.is_null() || !unsafe { IsWindow(hwnd) }.as_bool() {
        return;
    }
    let prop_val = unsafe { GetPropW(hwnd, state_prop_name()) };
    if !prop_val.0.is_null() {
        let ptr = prop_val.0 as *mut SubclassWindowState;
        let same_thread = unsafe { GetWindowThreadProcessId(hwnd, None) } == unsafe { GetCurrentThreadId() };
        let at_head = unsafe { get_wnd_proc_raw(hwnd) } == self_wnd_proc_raw();
        if same_thread && at_head {
            unsafe {
                let prev = (*ptr).prev_proc_raw;
                if prev != 0 {
                    let _ = set_wnd_proc_raw(hwnd, prev);
                }
                let _ = RemovePropW(hwnd, state_prop_name());
                drop(Box::from_raw(ptr));
            }
        } else {
            unsafe {
                (*ptr).detached = true;
            }
        }
    }

    if let Some(func) = resolve_dwm_set_attr() {
        let dark = BOOL(0);
        unsafe {
            let _ = func(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                (&dark as *const BOOL).cast::<c_void>(),
                core::mem::size_of::<BOOL>() as u32,
            );
            set_dwm_u32(func, hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, 0);
            set_dwm_u32(func, hwnd, DWMWA_BORDER_COLOR, DWM_COLOR_DEFAULT);
            set_dwm_u32(func, hwnd, DWMWA_CAPTION_COLOR, DWM_COLOR_DEFAULT);
            set_dwm_u32(func, hwnd, DWMWA_TEXT_COLOR, DWM_COLOR_DEFAULT);
            set_dwm_u32(func, hwnd, DWMWA_SYSTEMBACKDROP_TYPE, 0);
        }
    }

    let mut cls = [0u16; 32];
    let len = unsafe { GetClassNameW(hwnd, &mut cls) };
    if len > 0 && String::from_utf16_lossy(&cls[..len as usize]).eq_ignore_ascii_case("#32770") {
        apply_dialog_tree_theme(hwnd, false, false);
    }

    unsafe {
        let _ = SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
        let _ = RedrawWindow(hwnd, None, None, RDW_FRAME | RDW_INVALIDATE);
    }
}
