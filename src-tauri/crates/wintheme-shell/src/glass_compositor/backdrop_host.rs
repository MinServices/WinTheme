use windows::core::{Interface, PCWSTR, Result};
use windows::Foundation::Numerics::Vector2;
use windows::Win32::Foundation::{HINSTANCE, HWND, LRESULT, RECT};
use windows::Win32::Graphics::Dwm::{DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMWINDOWATTRIBUTE};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::{
    CreateDispatcherQueueController, DispatcherQueueOptions, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT,
};
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetWindow, GetWindowLongW, IsWindowVisible, LoadCursorW,
    RegisterClassW, SetCursor, SetWindowPos, ShowWindowAsync, GWL_EXSTYLE, GW_HWNDPREV,
    HWND_TOPMOST, IDC_ARROW, IDC_HAND, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, WINDOW_EX_STYLE,
    WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{
    CompositionColorBrush, CompositionGeometricClip, CompositionRoundedRectangleGeometry,
    Compositor, ContainerVisual, SpriteVisual,
};
use windows::UI::Color;

const WS_EX_NOREDIRECTIONBITMAP_FLAG: u32 = 0x0020_0000;
const DWMWA_USE_HOSTBACKDROPBRUSH_ATTR: DWMWINDOWATTRIBUTE = DWMWINDOWATTRIBUTE(17);
const WM_NCACTIVATE: u32 = 0x0086;
const WM_MOUSEACTIVATE: u32 = 0x0021;
const MA_NOACTIVATE: isize = 3;

/// Holds GPU `Windows.UI.Composition` layers attached to a single transparent Win32 shell surface HWND.
pub struct GlassSurfaceHost {
    _target: DesktopWindowTarget,
    root: ContainerVisual,
    blur_visual: SpriteVisual,
    tint_visual: SpriteVisual,
    tint_brush: CompositionColorBrush,
    rim_visual: SpriteVisual,
    rim_brush: CompositionColorBrush,
    clip_geo: CompositionRoundedRectangleGeometry,
    clip: CompositionGeometricClip,
    clip_active: Option<bool>,
    last_glass_enabled: Option<bool>,
    host_attr_ok: bool,
}

/// Shared WinRT `Compositor` context living on the Win32 shell UI thread.
pub struct CompositorRuntime {
    _dq_controller: windows::System::DispatcherQueueController,
    compositor: Compositor,
}

impl CompositorRuntime {
    pub fn initialize_on_current_thread() -> Result<Self> {
        let opts = DispatcherQueueOptions {
            dwSize: core::mem::size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_NONE,
        };
        let dq = unsafe { CreateDispatcherQueueController(opts) }?;
        let compositor = Compositor::new()?;
        Ok(Self {
            _dq_controller: dq,
            compositor,
        })
    }

    pub fn attach_window(&self, hwnd: HWND) -> Result<GlassSurfaceHost> {
        let use_host_backdrop: i32 = 1;
        let host_attr_ok = unsafe {
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_HOSTBACKDROPBRUSH_ATTR,
                (&use_host_backdrop as *const i32).cast(),
                core::mem::size_of::<i32>() as u32,
            )
        }
        .is_ok();
        let margins = MARGINS {
            cxLeftWidth: -1,
            cxRightWidth: -1,
            cyTopHeight: -1,
            cyBottomHeight: -1,
        };
        let _ = unsafe { DwmExtendFrameIntoClientArea(hwnd, &margins) };
        if !host_attr_ok {
            enable_wca_acrylic_fallback(hwnd, true, 96);
        }

        let interop: ICompositorDesktopInterop = self.compositor.cast()?;
        let target: DesktopWindowTarget =
            unsafe { interop.CreateDesktopWindowTarget(hwnd, false) }?;

        let root = self.compositor.CreateContainerVisual()?;
        root.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
        target.SetRoot(&root)?;

        let clip_geo = self.compositor.CreateRoundedRectangleGeometry()?;
        let clip = self.compositor.CreateGeometricClip()?;
        clip.SetGeometry(&clip_geo)?;
        root.SetClip(&clip)?;

        let blur_visual = self.compositor.CreateSpriteVisual()?;
        blur_visual.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
        if let Ok(backdrop) = self.compositor.CreateHostBackdropBrush() {
            let _ = blur_visual.SetBrush(&backdrop);
        }

        let tint_visual = self.compositor.CreateSpriteVisual()?;
        tint_visual.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
        let tint_brush = self
            .compositor
            .CreateColorBrushWithColor(Color { A: 56, R: 22, G: 26, B: 36 })?;
        tint_visual.SetBrush(&tint_brush)?;

        // Specular top highlight rim only (1.5px high, NOT full height).
        let rim_visual = self.compositor.CreateSpriteVisual()?;
        rim_visual.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 0.0 })?;
        rim_visual.SetSize(Vector2 { X: 0.0, Y: 1.5 })?;
        let rim_brush = self
            .compositor
            .CreateColorBrushWithColor(Color { A: 48, R: 255, G: 255, B: 255 })?;
        rim_visual.SetBrush(&rim_brush)?;

        let children = root.Children()?;
        children.InsertAtBottom(&blur_visual)?;
        children.InsertAbove(&tint_visual, &blur_visual)?;
        children.InsertAbove(&rim_visual, &tint_visual)?;

        Ok(GlassSurfaceHost {
            _target: target,
            root,
            blur_visual,
            tint_visual,
            tint_brush,
            rim_visual,
            rim_brush,
            clip_geo,
            clip,
            clip_active: Some(true),
            last_glass_enabled: None,
            host_attr_ok,
        })
    }

    pub fn host_attr_enabled(host: &GlassSurfaceHost) -> bool {
        host.host_attr_ok
    }

    pub fn resize_surface_clip(host: &mut GlassSurfaceHost, width: f32, height: f32, radius: f32) {
        if host.clip_active == Some(true) {
            let _ = host.clip_geo.SetSize(Vector2 {
                X: width.max(1.0),
                Y: height.max(1.0),
            });
            let _ = host.clip_geo.SetCornerRadius(Vector2 { X: radius, Y: radius });
        }
    }

    pub fn set_surface_opacity(host: &GlassSurfaceHost, opacity: f32) {
        let _ = host.root.SetOpacity(opacity.clamp(0.0, 1.0));
    }

    pub fn update_surface(
        &self,
        host: &mut GlassSurfaceHost,
        width: f32,
        height: f32,
        radius: f32,
        is_dark: bool,
        frost_pct: u8,
        enable_live_glass: bool,
    ) {
        let want_clip = radius > 0.5;
        if host.clip_active != Some(want_clip) {
            host.clip_active = Some(want_clip);
            if want_clip {
                let _ = host.root.SetClip(&host.clip);
            } else {
                let _ = host.root.SetClip(None);
            }
        }
        if want_clip {
            let _ = host.clip_geo.SetSize(Vector2 {
                X: width.max(1.0),
                Y: height.max(1.0),
            });
            let _ = host.clip_geo.SetCornerRadius(Vector2 { X: radius, Y: radius });
        }

        if host.last_glass_enabled != Some(enable_live_glass) {
            host.last_glass_enabled = Some(enable_live_glass);
            if enable_live_glass {
                if let Ok(backdrop) = self.compositor.CreateHostBackdropBrush() {
                    let _ = host.blur_visual.SetBrush(&backdrop);
                }
                let _ = host.blur_visual.SetIsVisible(true);
            } else {
                let _ = host.blur_visual.SetIsVisible(false);
            }
        }

        let frost_ratio = f32::from(frost_pct.min(100)) / 100.0;
        let edge_strip = radius <= 0.5;
        let alpha = if enable_live_glass {
            if edge_strip {
                // Keep TopMenuBar glass rich enough (smoked dark or milky white) to maintain crisp text contrast.
                if is_dark {
                    (132.0 + frost_ratio * 54.0).round().clamp(132.0, 186.0) as u8
                } else {
                    (182.0 + frost_ratio * 40.0).round().clamp(182.0, 222.0) as u8
                }
            } else if is_dark {
                (28.0 + frost_ratio * 78.0).round().clamp(28.0, 118.0) as u8
            } else {
                (24.0 + frost_ratio * 84.0).round().clamp(24.0, 116.0) as u8
            }
        } else if edge_strip {
            if is_dark { 238 } else { 244 }
        } else if is_dark {
            228
        } else {
            232
        };
        let (r, g, b) = if edge_strip {
            if is_dark { (14, 18, 28) } else { (246, 249, 255) }
        } else if is_dark {
            (18, 22, 34)
        } else {
            (248, 251, 255)
        };
        let _ = host.tint_brush.SetColor(Color {
            A: alpha,
            R: r,
            G: g,
            B: b,
        });
        let _ = host.tint_visual.SetIsVisible(true);

        let rim_alpha = if is_dark { 44 } else { 118 };
        let _ = host.rim_brush.SetColor(Color {
            A: rim_alpha,
            R: 255,
            G: 255,
            B: 255,
        });
        let _ = host.rim_visual.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 0.0 });
        let _ = host.rim_visual.SetSize(Vector2 { X: 0.0, Y: 1.5 });
    }
}

/// Evaluates whether live GPU backdrop glass can run safely (blocks black screen on fullscreen/off transparency).
pub fn should_use_live_glass_backdrop(
    anti_freeze_guard: bool,
    on_battery_or_saver: bool,
    fullscreen_game_active: bool,
    windows_transparency_enabled: bool,
) -> bool {
    if !windows_transparency_enabled {
        return false;
    }
    if anti_freeze_guard && (on_battery_or_saver || fullscreen_game_active) {
        return false;
    }
    true
}

/// Creates a transparent `WS_EX_NOREDIRECTIONBITMAP` compositor backdrop window paired with an independent `WS_EX_LAYERED` overlay.
pub fn create_glass_window_pair(
    compositor: &CompositorRuntime,
    back_class: &str,
    front_class: &str,
    front_proc: unsafe extern "system" fn(
        HWND,
        u32,
        windows::Win32::Foundation::WPARAM,
        windows::Win32::Foundation::LPARAM,
    ) -> LRESULT,
    init_w: i32,
    init_h: i32,
) -> Option<(HWND, HWND, Option<GlassSurfaceHost>)> {
    let hinst: HINSTANCE = unsafe { GetModuleHandleW(None) }.ok()?.into();
    let arrow = unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default();

    let back_w: Vec<u16> = back_class.encode_utf16().chain(core::iter::once(0)).collect();
    let front_w: Vec<u16> = front_class.encode_utf16().chain(core::iter::once(0)).collect();

    let wc_back = WNDCLASSW {
        lpfnWndProc: Some(def_arrow_wnd_proc),
        hInstance: hinst,
        hCursor: arrow,
        lpszClassName: PCWSTR(back_w.as_ptr()),
        ..Default::default()
    };
    let wc_front = WNDCLASSW {
        lpfnWndProc: Some(front_proc),
        hInstance: hinst,
        hCursor: arrow,
        lpszClassName: PCWSTR(front_w.as_ptr()),
        ..Default::default()
    };
    let _ = unsafe { RegisterClassW(&wc_back) };
    let _ = unsafe { RegisterClassW(&wc_front) };

    let back_ex = WINDOW_EX_STYLE(
        WS_EX_TOPMOST.0 | WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0 | WS_EX_NOREDIRECTIONBITMAP_FLAG,
    );
    let back_hwnd = unsafe {
        CreateWindowExW(
            back_ex,
            PCWSTR(back_w.as_ptr()),
            PCWSTR::null(),
            WS_POPUP,
            0,
            0,
            init_w,
            init_h,
            None,
            None,
            hinst,
            None,
        )
    }
    .ok()?;

    let front_ex = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED;
    let front_hwnd = unsafe {
        CreateWindowExW(
            front_ex,
            PCWSTR(front_w.as_ptr()),
            PCWSTR::null(),
            WS_POPUP,
            0,
            0,
            init_w,
            init_h,
            None,
            None,
            hinst,
            None,
        )
    }
    .ok()?;

    let surface_host = compositor.attach_window(back_hwnd).ok();
    Some((back_hwnd, front_hwnd, surface_host))
}

/// Positions layered foreground & backdrop windows independently (allowing transparent icon magnification headroom).
pub fn position_glass_window_split(back_hwnd: HWND, front_hwnd: HWND, back: RECT, front: RECT) {
    let fw = (front.right - front.left).max(16);
    let fh = (front.bottom - front.top).max(16);
    let bw = (back.right - back.left).max(16);
    let bh = (back.bottom - back.top).max(16);
    unsafe {
        let _ = SetWindowPos(
            front_hwnd,
            HWND_TOPMOST,
            front.left,
            front.top,
            fw,
            fh,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        let _ = SetWindowPos(
            back_hwnd,
            front_hwnd,
            back.left,
            back.top,
            bw,
            bh,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }
}

/// Re-asserts split topmost pairing only if hidden or internal back/front pairing slipped.
pub fn ensure_window_pair_split_topmost(back_hwnd: HWND, front_hwnd: HWND, back: RECT, front: RECT) {
    let front_vis = unsafe { IsWindowVisible(front_hwnd) }.as_bool();
    let back_vis = unsafe { IsWindowVisible(back_hwnd) }.as_bool();
    let back_below_front = unsafe { GetWindow(back_hwnd, GW_HWNDPREV) }.is_ok_and(|p| p == front_hwnd);
    let front_is_topmost = (unsafe { GetWindowLongW(front_hwnd, GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST.0) != 0;
    if !front_vis || !back_vis || !back_below_front || !front_is_topmost {
        position_glass_window_split(back_hwnd, front_hwnd, back, front);
    }
}

/// Positions both layered foreground & backdrop surfaces identically with `back_hwnd` locked beneath `front_hwnd`.
pub fn position_glass_window_pair(back_hwnd: HWND, front_hwnd: HWND, x: i32, y: i32, w: i32, h: i32) {
    let r = RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    };
    position_glass_window_split(back_hwnd, front_hwnd, r, r);
}

/// Re-asserts topmost pairing only if hidden or internal back/front pairing slipped.
pub fn ensure_window_pair_topmost(back_hwnd: HWND, front_hwnd: HWND, x: i32, y: i32, w: i32, h: i32) {
    let r = RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    };
    ensure_window_pair_split_topmost(back_hwnd, front_hwnd, r, r);
}

/// Asynchronously hides a backdrop+foreground layered window pair without blocking or stealing focus.
pub fn hide_window_pair(back_hwnd: HWND, front_hwnd: HWND) {
    if !front_hwnd.0.is_null() {
        unsafe {
            let _ = ShowWindowAsync(front_hwnd, SW_HIDE);
        }
    }
    if !back_hwnd.0.is_null() {
        unsafe {
            let _ = ShowWindowAsync(back_hwnd, SW_HIDE);
        }
    }
}

/// Handles `WM_SETCURSOR` cleanly so Windows never gets stuck showing a spinning wait cursor.
pub fn apply_shell_cursor(clickable_hover: bool) -> LRESULT {
    let id = if clickable_hover { IDC_HAND } else { IDC_ARROW };
    if let Ok(cur) = unsafe { LoadCursorW(None, id) } {
        unsafe {
            let _ = SetCursor(cur);
        }
    }
    LRESULT(1)
}

/// Requests `WM_MOUSELEAVE` delivery so dock magnification collapses smoothly when leaving.
pub fn track_mouse_leave(hwnd: HWND) {
    let mut tme = TRACKMOUSEEVENT {
        cbSize: core::mem::size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: hwnd,
        dwHoverTime: 0,
    };
    let _ = unsafe { TrackMouseEvent(&mut tme) };
}

unsafe extern "system" fn def_arrow_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: windows::Win32::Foundation::WPARAM,
    lparam: windows::Win32::Foundation::LPARAM,
) -> LRESULT {
    const WM_SETCURSOR: u32 = 0x0020;
    match msg {
        WM_SETCURSOR => apply_shell_cursor(false),
        WM_NCACTIVATE => LRESULT(1),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE),
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn enable_wca_acrylic_fallback(hwnd: HWND, is_dark: bool, alpha: u8) {
    use core::ffi::c_void;
    use windows::Win32::Foundation::BOOL;
    use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};

    #[repr(C)]
    struct AccentPolicy {
        accent_state: i32,
        accent_flags: i32,
        gradient_color: u32,
        animation_id: i32,
    }
    #[repr(C)]
    struct WindowCompositionAttribData {
        attrib: i32,
        pv_data: *mut c_void,
        cb_data: usize,
    }
    type SetWcaFn = unsafe extern "system" fn(HWND, *mut WindowCompositionAttribData) -> BOOL;

    let mod_name: Vec<u16> = "user32.dll\0".encode_utf16().collect();
    let Ok(hmod) = (unsafe { GetModuleHandleW(PCWSTR(mod_name.as_ptr())) }) else {
        return;
    };
    let Some(proc_ptr) = (unsafe { GetProcAddress(hmod, windows::core::s!("SetWindowCompositionAttribute")) })
    else {
        return;
    };
    let set_wca: SetWcaFn = unsafe { core::mem::transmute(proc_ptr) };
    let bgr = if is_dark { 0x0022_1612u32 } else { 0x00FF_F9F6u32 };
    let mut accent = AccentPolicy {
        accent_state: 4, // ACCENT_ENABLE_ACRYLICBLURBEHIND
        accent_flags: 2,
        gradient_color: (u32::from(alpha) << 24) | bgr,
        animation_id: 0,
    };
    let mut data = WindowCompositionAttribData {
        attrib: 19, // WCA_ACCENT_POLICY
        pv_data: (&mut accent as *mut AccentPolicy).cast::<c_void>(),
        cb_data: core::mem::size_of::<AccentPolicy>(),
    };
    let _ = unsafe { set_wca(hwnd, &mut data) };
}
