use core::ffi::c_void;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, AC_SRC_ALPHA,
    AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, DefWindowProcW, DestroyWindow, GetForegroundWindow,
    GetWindowLongPtrW, GetWindowThreadProcessId, IsIconic, PostMessageW, SetForegroundWindow,
    SetWindowLongPtrW, ShowWindowAsync, UpdateLayeredWindow, GWLP_USERDATA, SW_MINIMIZE,
    SW_RESTORE, SW_SHOW, SW_SHOWNORMAL, ULW_ALPHA, WM_CLOSE, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_RBUTTONUP,
};
use wintheme_ipc::shm_contract::WinThemeShellState;

use crate::glass_compositor::backdrop_host::{
    apply_shell_cursor, create_glass_window_pair, ensure_window_pair_split_topmost,
    hide_window_pair, position_glass_window_split, track_mouse_leave, CompositorRuntime,
    GlassSurfaceHost,
};
use crate::taskbar_host::pinned_apps::{collect_dock_items, DockAppItem};
use crate::taskbar_host::work_area::primary_monitor_rect;

use super::dock_renderer::{
    composite_dock_chrome_pixels, compute_dock_layout, DockIconSlot, FIXED_DOCK_ICON_PX,
};
use super::dock_smart_hide::{compute_dock_slide_rects, should_hide_dock_smart};

const DOCK_ANIM_DURATION_MS: f32 = 180.0;

const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_DISPLAYCHANGE: u32 = 0x007E;
const WM_SETCURSOR: u32 = 0x0020;
const WM_NCACTIVATE: u32 = 0x0086;
const WM_MOUSEACTIVATE: u32 = 0x0021;
const MA_NOACTIVATE: isize = 3;

pub struct DockController {
    back_hwnd: HWND,
    front_hwnd: HWND,
    surface_host: Option<GlassSurfaceHost>,
    items: Vec<DockAppItem>,
    slots: Vec<DockIconSlot>,
    cached_pixels: Vec<u8>,
    bounds: RECT,
    backdrop_bounds: RECT,
    corner_radius: f32,
    hover_index: Option<usize>,
    hover_axis_screen: Option<f32>,
    want_hidden: bool,
    is_hidden: bool,
    anim_progress: f32,
    last_anim_tick_ms: u64,
    display_dirty: bool,
    last_refresh_tick: u64,
    last_topmost_tick: u64,
    last_hide_check_tick: u64,
    last_state_seq: u32,
    last_fg_hwnd: isize,
    last_is_dark: bool,
    last_refraction: u8,
    last_accent: u32,
    last_pos: u32,
    last_icon_size: i32,
    last_magnify: bool,
}

impl DockController {
    pub fn create(compositor: &CompositorRuntime) -> Option<Self> {
        let (back_hwnd, front_hwnd, surface_host) = create_glass_window_pair(
            compositor,
            "WinThemeDockBackdrop",
            "WinThemeDockWindow",
            dock_front_wnd_proc,
            200,
            64,
        )?;
        Some(Self {
            back_hwnd,
            front_hwnd,
            surface_host,
            items: Vec::new(),
            slots: Vec::new(),
            cached_pixels: Vec::new(),
            bounds: RECT::default(),
            backdrop_bounds: RECT::default(),
            corner_radius: 18.0,
            hover_index: None,
            hover_axis_screen: None,
            want_hidden: false,
            is_hidden: false,
            anim_progress: 1.0,
            last_anim_tick_ms: 0,
            display_dirty: false,
            last_refresh_tick: 0,
            last_topmost_tick: 0,
            last_hide_check_tick: 0,
            last_state_seq: 0,
            last_fg_hwnd: 0,
            last_is_dark: true,
            last_refraction: 60,
            last_accent: 0x00D4_7800,
            last_pos: 0,
            last_icon_size: FIXED_DOCK_ICON_PX,
            last_magnify: false,
        })
    }

    pub fn is_animating(&self) -> bool {
        (self.want_hidden && self.anim_progress > 0.0)
            || (!self.want_hidden && self.anim_progress < 1.0)
    }

    pub fn hwnd_u64(&self) -> u64 {
        self.front_hwnd.0 as usize as u64
    }

    pub fn register_self_ptr(&mut self) {
        let raw = (self as *mut Self) as isize;
        unsafe { SetWindowLongPtrW(self.front_hwnd, GWLP_USERDATA, raw) };
    }

    pub fn hide(&mut self) {
        self.want_hidden = true;
        self.is_hidden = true;
        self.anim_progress = 0.0;
        self.hover_index = None;
        self.hover_axis_screen = None;
        hide_window_pair(self.back_hwnd, self.front_hwnd);
    }

    pub fn diagnostic_summary(&self) -> (bool, bool, bool, bool, RECT) {
        use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsWindowVisible};
        let mut r = RECT::default();
        let _ = unsafe { GetWindowRect(self.front_hwnd, &mut r) };
        let host_attr = self
            .surface_host
            .as_ref()
            .is_some_and(CompositorRuntime::host_attr_enabled);
        (
            self.surface_host.is_some(),
            host_attr,
            unsafe { IsWindowVisible(self.back_hwnd) }.as_bool(),
            unsafe { IsWindowVisible(self.front_hwnd) }.as_bool(),
            r,
        )
    }

    pub fn ensure_topmost(&self) {
        if self.is_hidden || self.is_animating() || self.bounds.right <= self.bounds.left {
            return;
        }
        ensure_window_pair_split_topmost(
            self.back_hwnd,
            self.front_hwnd,
            self.backdrop_bounds,
            self.bounds,
        );
    }

    pub fn update_frame(
        &mut self,
        compositor: &CompositorRuntime,
        state: &WinThemeShellState,
        live_glass: bool,
        now_tick_ms: u64,
        force: bool,
    ) {
        let fg = unsafe { GetForegroundWindow() }.0 as isize;
        let mon = primary_monitor_rect();

        if self.items.is_empty() || force || self.last_pos != state.dock_position {
            if self.items.is_empty() {
                self.items = collect_dock_items(fg);
            }
            let rest = compute_dock_layout(
                mon,
                state.dock_position,
                FIXED_DOCK_ICON_PX,
                self.items.len(),
                None,
                state.dock_magnification != 0,
            );
            self.backdrop_bounds = rest.backdrop_bounds;
        }

        let mut revealed_now = false;
        let hide_check_due = force
            || self.last_state_seq != state.config_seq
            || now_tick_ms.saturating_sub(self.last_hide_check_tick) >= 60;
        if hide_check_due {
            self.last_hide_check_tick = now_tick_ms;
            let next_want_hide = should_hide_dock_smart(
                mon,
                self.backdrop_bounds,
                state.dock_position,
                state.dock_auto_hide != 0,
                state.dock_smart_hide != 0,
                self.is_hidden || self.want_hidden,
                &[self.back_hwnd.0 as isize, self.front_hwnd.0 as isize],
            );
            if next_want_hide != self.want_hidden {
                self.want_hidden = next_want_hide;
                self.last_anim_tick_ms = now_tick_ms;
                if next_want_hide {
                    self.hover_index = None;
                    self.hover_axis_screen = None;
                } else if self.is_hidden {
                    self.is_hidden = false;
                    revealed_now = true;
                }
            }
        }

        let mut anim_stepped = false;
        if self.is_animating() {
            let dt = now_tick_ms.saturating_sub(self.last_anim_tick_ms).clamp(1, 50) as f32;
            self.last_anim_tick_ms = now_tick_ms;
            let delta = dt / DOCK_ANIM_DURATION_MS;
            if self.want_hidden {
                self.anim_progress = (self.anim_progress - delta).max(0.0);
                if self.anim_progress <= 0.0 {
                    self.is_hidden = true;
                    hide_window_pair(self.back_hwnd, self.front_hwnd);
                    self.last_state_seq = state.config_seq;
                    self.last_fg_hwnd = fg;
                    return;
                }
            } else {
                self.anim_progress = (self.anim_progress + delta).min(1.0);
            }
            anim_stepped = true;
        } else if self.is_hidden {
            self.last_state_seq = state.config_seq;
            self.last_fg_hwnd = fg;
            return;
        }

        let should_scan = force
            || revealed_now
            || self.display_dirty
            || self.bounds.right <= self.bounds.left
            || self.last_state_seq != state.config_seq
            || (fg != self.last_fg_hwnd && now_tick_ms.saturating_sub(self.last_refresh_tick) >= 180)
            || now_tick_ms.saturating_sub(self.last_refresh_tick) >= 1_200;

        if !should_scan {
            if anim_stepped && !self.cached_pixels.is_empty() {
                self.present_slide_frame();
                return;
            }
            if now_tick_ms.saturating_sub(self.last_topmost_tick) >= 1_500 {
                self.last_topmost_tick = now_tick_ms;
                self.ensure_topmost();
            }
            return;
        }
        self.display_dirty = false;

        self.items = collect_dock_items(fg);
        self.last_fg_hwnd = fg;
        self.last_refresh_tick = now_tick_ms;
        self.last_topmost_tick = now_tick_ms;
        self.last_state_seq = state.config_seq;
        self.last_is_dark = state.is_dark != 0;
        self.last_refraction = state.glass_refraction_strength as u8;
        self.last_accent = state.accent_colorref;
        self.last_pos = state.dock_position;
        self.last_icon_size = FIXED_DOCK_ICON_PX;
        self.last_magnify = state.dock_magnification != 0;

        self.relayout_and_redraw(Some((compositor, state, live_glass)));
    }

    fn present_slide_frame(&self) {
        let fw = (self.bounds.right - self.bounds.left).max(16);
        let fh = (self.bounds.bottom - self.bounds.top).max(16);
        let (back_r, front_r, alpha) = compute_dock_slide_rects(
            self.backdrop_bounds,
            self.bounds,
            self.last_pos,
            self.anim_progress,
        );
        if let Some(ref host) = self.surface_host {
            CompositorRuntime::set_surface_opacity(host, f32::from(alpha) / 255.0);
        }
        paint_layered_dock_surface(
            self.front_hwnd,
            front_r.left,
            front_r.top,
            fw,
            fh,
            alpha,
            &self.cached_pixels,
        );
        position_glass_window_split(self.back_hwnd, self.front_hwnd, back_r, front_r);
    }

    fn relayout_and_redraw(
        &mut self,
        compositor_update: Option<(&CompositorRuntime, &WinThemeShellState, bool)>,
    ) {
        let mon = primary_monitor_rect();
        let geom = compute_dock_layout(
            mon,
            self.last_pos,
            self.last_icon_size,
            self.items.len(),
            self.hover_axis_screen,
            self.last_magnify,
        );
        self.bounds = geom.bounds;
        self.backdrop_bounds = geom.backdrop_bounds;
        self.corner_radius = geom.corner_radius;
        self.slots = geom.slots;

        let bw = (self.backdrop_bounds.right - self.backdrop_bounds.left).max(16);
        let bh = (self.backdrop_bounds.bottom - self.backdrop_bounds.top).max(16);

        if let Some((compositor, state, live_glass)) = compositor_update {
            if let Some(ref mut host) = self.surface_host {
                compositor.update_surface(
                    host,
                    bw as f32,
                    bh as f32,
                    self.corner_radius,
                    state.is_dark != 0,
                    state.glass_frost as u8,
                    live_glass,
                );
            }
        } else if let Some(ref mut host) = self.surface_host {
            CompositorRuntime::resize_surface_clip(host, bw as f32, bh as f32, self.corner_radius);
        }

        self.cached_pixels = composite_dock_chrome_pixels(
            self.bounds,
            self.backdrop_bounds,
            self.corner_radius,
            self.last_is_dark,
            self.last_refraction,
            self.last_accent,
            &self.items,
            &self.slots,
            self.last_pos,
        );
        self.present_slide_frame();
    }

    fn hit_test_slot(&self, local_x: i32, local_y: i32) -> Option<usize> {
        self.slots
            .iter()
            .find(|s| {
                local_x >= s.x - 4
                    && local_x <= s.x + s.size + 4
                    && local_y >= s.y - 4
                    && local_y <= s.y + s.size + 4
            })
            .map(|s| s.item_index)
    }

    fn handle_click(&mut self, local_x: i32, local_y: i32, right_click: bool) {
        let Some(idx) = self.hit_test_slot(local_x, local_y) else {
            return;
        };
        let Some(item) = self.items.get(idx).cloned() else {
            return;
        };
        if let Some(&target_raw) = item.hwnds.first() {
            let hwnd = HWND(target_raw as *mut c_void);
            if right_click {
                let _ = unsafe { PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0)) };
                return;
            }
            if item.is_active && !unsafe { IsIconic(hwnd) }.as_bool() {
                let _ = unsafe { ShowWindowAsync(hwnd, SW_MINIMIZE) };
                return;
            }
            let mut pid = 0u32;
            unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
            if pid != 0 {
                unsafe {
                    let _ = AllowSetForegroundWindow(pid);
                }
            }
            if unsafe { IsIconic(hwnd) }.as_bool() {
                let _ = unsafe { ShowWindowAsync(hwnd, SW_RESTORE) };
            } else {
                let _ = unsafe { ShowWindowAsync(hwnd, SW_SHOW) };
            }
            let _ = unsafe { SetForegroundWindow(hwnd) };
            return;
        }

        if !right_click {
            if let Some(ref launch) = item.launch_path {
                let path_w: Vec<u16> = launch
                    .to_string_lossy()
                    .encode_utf16()
                    .chain(std::iter::once(0))
                    .collect();
                let op: Vec<u16> = "open\0".encode_utf16().collect();
                unsafe {
                    let _ = ShellExecuteW(
                        None,
                        PCWSTR(op.as_ptr()),
                        PCWSTR(path_w.as_ptr()),
                        PCWSTR::null(),
                        PCWSTR::null(),
                        SW_SHOWNORMAL,
                    );
                }
            }
        }
    }
}

impl Drop for DockController {
    fn drop(&mut self) {
        if !self.front_hwnd.0.is_null() {
            unsafe {
                let _ = SetWindowLongPtrW(self.front_hwnd, GWLP_USERDATA, 0);
                let _ = DestroyWindow(self.front_hwnd);
            }
        }
        if !self.back_hwnd.0.is_null() {
            unsafe {
                let _ = DestroyWindow(self.back_hwnd);
            }
        }
    }
}

unsafe extern "system" fn dock_front_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) };
    if ptr != 0 {
        let controller = unsafe { &mut *(ptr as *mut DockController) };
        match msg {
            WM_SETCURSOR => {
                return apply_shell_cursor(controller.hover_index.is_some());
            }
            WM_NCACTIVATE => return LRESULT(1),
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE),
            WM_DISPLAYCHANGE => {
                controller.display_dirty = true;
            }
            WM_MOUSEMOVE => {
                track_mouse_leave(hwnd);
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let next_hover = controller.hit_test_slot(x, y);
                let axis = match controller.last_pos {
                    1 | 2 => (controller.bounds.top + y) as f32,
                    _ => (controller.bounds.left + x) as f32,
                };
                let slot_changed = next_hover != controller.hover_index;
                let axis_moved = controller
                    .hover_axis_screen
                    .is_none_or(|prev| (prev - axis).abs() >= 1.5);
                controller.hover_index = next_hover;
                if controller.last_magnify && (slot_changed || axis_moved) {
                    controller.hover_axis_screen = Some(axis);
                    controller.relayout_and_redraw(None);
                }
            }
            WM_MOUSELEAVE => {
                if controller.hover_index.is_some() || controller.hover_axis_screen.is_some() {
                    controller.hover_index = None;
                    controller.hover_axis_screen = None;
                    if controller.last_magnify {
                        controller.relayout_and_redraw(None);
                    }
                }
            }
            WM_LBUTTONUP => {
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                controller.handle_click(x, y, false);
                return LRESULT(0);
            }
            WM_RBUTTONUP => {
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                controller.handle_click(x, y, true);
                return LRESULT(0);
            }
            _ => {}
        }
    }
    match msg {
        WM_SETCURSOR => apply_shell_cursor(false),
        WM_NCACTIVATE => LRESULT(1),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE),
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn paint_layered_dock_surface(
    hwnd: HWND,
    dst_x: i32,
    dst_y: i32,
    width: i32,
    height: i32,
    alpha_const: u8,
    chrome_bgra: &[u8],
) {
    let mem_dc: HDC = unsafe { CreateCompatibleDC(None) };
    if mem_dc.is_invalid() {
        return;
    }

    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: core::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height, // top-down DIB
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    let mut bits_ptr: *mut c_void = core::ptr::null_mut();
    let Ok(dib): Result<HBITMAP, _> =
        (unsafe { CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0) })
    else {
        unsafe {
            let _ = DeleteDC(mem_dc);
        }
        return;
    };
    if bits_ptr.is_null() {
        unsafe {
            let _ = DeleteObject(dib);
            let _ = DeleteDC(mem_dc);
        }
        return;
    }

    let expected = (width * height * 4) as usize;
    if chrome_bgra.len() == expected {
        unsafe {
            core::ptr::copy_nonoverlapping(chrome_bgra.as_ptr(), bits_ptr.cast::<u8>(), expected);
        }
    }

    let old = unsafe { SelectObject(mem_dc, dib) };
    let pt_dst = POINT { x: dst_x, y: dst_y };
    let pt_src = POINT { x: 0, y: 0 };
    let size = SIZE { cx: width, cy: height };
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: alpha_const,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    unsafe {
        let _ = UpdateLayeredWindow(
            hwnd,
            None,
            Some(&pt_dst),
            Some(&size),
            mem_dc,
            Some(&pt_src),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        );
        let _ = SelectObject(mem_dc, old);
        let _ = DeleteObject(dib);
        let _ = DeleteDC(mem_dc);
    }
}
