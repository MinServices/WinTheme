use core::ffi::c_void;
use std::sync::{Arc, Mutex};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, DestroyWindow, GetClassNameW, GetCursorPos, GetForegroundWindow,
    GetWindowLongPtrW, IsWindow, IsZoomed, PostMessageW, SetForegroundWindow, SetWindowLongPtrW,
    ShowWindowAsync, GWLP_USERDATA, SC_CLOSE, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_RBUTTONUP, WM_SYSCOMMAND,
};
use wintheme_ipc::shm_contract::WinThemeShellState;

use crate::glass_compositor::backdrop_host::{
    apply_shell_cursor, create_glass_window_pair, ensure_window_pair_topmost, hide_window_pair,
    position_glass_window_pair, track_mouse_leave, CompositorRuntime, GlassSurfaceHost,
};
use crate::taskbar_host::dock_icon_loader::{resolve_foreground_window_icon, DockIconBitmap};
use crate::taskbar_host::tray_proxy::{dispatch_tray_click, TrayEntry, TrayIconRegistry};
use crate::taskbar_host::work_area::primary_monitor_rect;

use super::app_menu_reader::{
    is_desktop_or_shell_window, try_read_win32_hmenu, AppMenuProbeWorker, AppMenuSourceKind,
    HmenuPopupPayload, HmenuPopupRequest, PopupDispatchTarget, RealAppMenuSnapshot,
    WM_APP_MENU_READY, WM_APP_SHOW_HMENU_POPUP,
};
use super::bar_contrast::WallpaperContrastMonitor;
use super::menubar_popup::{
    create_popup_owner_window, show_active_app_popup, show_hmenu_popup_menu,
    show_system_logo_popup,
};
use super::menubar_renderer::{
    MenuBarD2dResources, MenuBarRenderParams, TopBarHitAction, TopBarHitBox,
};
use super::system_sensors::{
    read_system_sensors_for_window, trigger_quick_settings_flyout, trigger_start_menu,
    TopBarSensors,
};

pub const MENUBAR_HEIGHT_PX: i32 = 28;
const WM_SETCURSOR: u32 = 0x0020;
const WM_NCACTIVATE: u32 = 0x0086;
const WM_MOUSEACTIVATE: u32 = 0x0021;
const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_DISPLAYCHANGE: u32 = 0x007E;
const MA_NOACTIVATE: isize = 3;

pub struct MenuBarController {
    back_hwnd: HWND,
    front_hwnd: HWND,
    popup_hwnd: HWND,
    surface_host: Option<GlassSurfaceHost>,
    d2d: Option<MenuBarD2dResources>,
    probe_worker: Option<AppMenuProbeWorker>,
    tray_registry: Arc<Mutex<TrayIconRegistry>>,
    hit_boxes: Vec<TopBarHitBox>,
    real_menu: Option<RealAppMenuSnapshot>,
    app_icon: Option<Arc<DockIconBitmap>>,
    last_sensors: Option<TopBarSensors>,
    last_tray_items: Vec<TrayEntry>,
    width: i32,
    left_cluster_right: i32,
    status_cluster_left: i32,
    hover_x: Option<i32>,
    hover_dirty: bool,
    display_dirty: bool,
    has_painted: bool,
    last_glyph_pixels: usize,
    last_refresh_tick: u64,
    last_topmost_tick: u64,
    last_state_seq: u32,
    last_tray_rev: u64,
    last_app_hwnd: isize,
    pending_uia_hwnd: isize,
    last_clock: String,
    last_is_dark: bool,
    last_bar_light_ink: bool,
    last_accent: u32,
    contrast_monitor: WallpaperContrastMonitor,
}

impl MenuBarController {
    pub fn create(
        compositor: &CompositorRuntime,
        tray_registry: Arc<Mutex<TrayIconRegistry>>,
    ) -> Option<Self> {
        let (back_hwnd, front_hwnd, surface_host) = create_glass_window_pair(
            compositor,
            "WinThemeMenuBarBackdrop",
            "WinThemeMenuBarWindow",
            menubar_front_proc,
            1920,
            MENUBAR_HEIGHT_PX,
        )?;
        let popup_hwnd = create_popup_owner_window().unwrap_or_default();
        let probe_worker = Some(AppMenuProbeWorker::start(front_hwnd));
        Some(Self {
            back_hwnd,
            front_hwnd,
            popup_hwnd,
            surface_host,
            d2d: MenuBarD2dResources::initialize(),
            probe_worker,
            tray_registry,
            hit_boxes: Vec::new(),
            real_menu: None,
            app_icon: None,
            last_sensors: None,
            last_tray_items: Vec::new(),
            width: 1920,
            left_cluster_right: 240,
            status_cluster_left: 1740,
            hover_x: None,
            hover_dirty: false,
            display_dirty: false,
            has_painted: false,
            last_glyph_pixels: 0,
            last_refresh_tick: 0,
            last_topmost_tick: 0,
            last_state_seq: 0,
            last_tray_rev: 0,
            last_app_hwnd: 0,
            pending_uia_hwnd: 0,
            last_clock: String::new(),
            last_is_dark: false,
            last_bar_light_ink: true,
            last_accent: 0,
            contrast_monitor: WallpaperContrastMonitor::default(),
        })
    }

    pub fn hwnd_u64(&self) -> u64 {
        self.front_hwnd.0 as usize as u64
    }

    pub fn register_self_ptr(&mut self) {
        let raw = (self as *mut Self) as isize;
        unsafe { SetWindowLongPtrW(self.front_hwnd, GWLP_USERDATA, raw) };
    }

    pub fn hide(&self) {
        hide_window_pair(self.back_hwnd, self.front_hwnd);
    }

    pub fn ensure_topmost(&self) {
        let mon = primary_monitor_rect();
        let width = (mon.right - mon.left).max(640);
        ensure_window_pair_topmost(
            self.back_hwnd,
            self.front_hwnd,
            mon.left,
            mon.top,
            width,
            MENUBAR_HEIGHT_PX,
        );
    }

    pub fn diagnostic_summary(&self) -> (bool, bool, bool, bool, RECT, usize) {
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
            self.last_glyph_pixels,
        )
    }

    pub fn update_frame(
        &mut self,
        compositor: &CompositorRuntime,
        state: &WinThemeShellState,
        live_glass: bool,
        now_tick_ms: u64,
        force: bool,
    ) {
        let raw_fg = unsafe { GetForegroundWindow() }.0 as isize;
        let eff_fg = self.resolve_effective_app_hwnd(raw_fg);
        let (tray_rev, visible_tray) = self
            .tray_registry
            .lock()
            .map(|mut reg| {
                if now_tick_ms.saturating_sub(self.last_refresh_tick) >= 2_000 {
                    reg.prune_dead_windows();
                }
                let items: Vec<TrayEntry> = reg
                    .entries
                    .iter()
                    .filter(|e| !e.hidden && (e.hicon != 0 || e.target_hwnd != 0))
                    .take(32)
                    .cloned()
                    .collect();
                (reg.revision, items)
            })
            .unwrap_or((0, Vec::new()));

        let is_dark = state.is_dark != 0;
        let seq_changed = self.last_state_seq != state.config_seq;
        let bar_light_ink =
            self.contrast_monitor
                .resolve(is_dark, now_tick_ms, force || seq_changed);
        let lt = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        let clock_now = format!("{:02}:{:02}", lt.wHour, lt.wMinute);
        let clock_changed = clock_now != self.last_clock;
        let app_changed = eff_fg != self.last_app_hwnd;

        let should_draw = force
            || app_changed
            || self.hover_dirty
            || self.display_dirty
            || !self.has_painted
            || seq_changed
            || self.last_tray_rev != tray_rev
            || self.last_is_dark != is_dark
            || self.last_bar_light_ink != bar_light_ink
            || self.last_accent != state.accent_colorref
            || clock_changed
            || now_tick_ms.saturating_sub(self.last_refresh_tick) >= 2_500;

        if !should_draw {
            if now_tick_ms.saturating_sub(self.last_topmost_tick) >= 1_500 {
                self.last_topmost_tick = now_tick_ms;
                self.ensure_topmost();
            }
            return;
        }

        if app_changed || force {
            self.last_app_hwnd = eff_fg;
            self.app_icon = resolve_foreground_window_icon(HWND(eff_fg as *mut c_void));
            self.refresh_real_app_menus(eff_fg);
        }

        let sensors = read_system_sensors_for_window(HWND(eff_fg as *mut c_void));
        self.hover_dirty = false;
        self.display_dirty = false;
        self.has_painted = true;
        self.last_refresh_tick = now_tick_ms;
        self.last_topmost_tick = now_tick_ms;
        self.last_state_seq = state.config_seq;
        self.last_tray_rev = tray_rev;
        self.last_clock = sensors.clock_hhmm.clone();
        self.last_is_dark = is_dark;
        self.last_bar_light_ink = bar_light_ink;
        self.last_accent = state.accent_colorref;
        self.last_sensors = Some(sensors.clone());
        self.last_tray_items = visible_tray.clone();

        let mon = primary_monitor_rect();
        let width = (mon.right - mon.left).max(640);
        self.width = width;

        if let Some(ref mut host) = self.surface_host {
            compositor.update_surface(
                host,
                width as f32,
                MENUBAR_HEIGHT_PX as f32,
                0.0,
                bar_light_ink,
                state.glass_frost as u8,
                live_glass,
            );
        }

        self.present_bar_contents(mon.left, mon.top, width, &sensors, &visible_tray);

        position_glass_window_pair(
            self.back_hwnd,
            self.front_hwnd,
            mon.left,
            mon.top,
            width,
            MENUBAR_HEIGHT_PX,
        );
    }

    fn resolve_effective_app_hwnd(&self, raw_fg: isize) -> isize {
        if raw_fg == 0
            || raw_fg == self.back_hwnd.0 as isize
            || raw_fg == self.front_hwnd.0 as isize
            || raw_fg == self.popup_hwnd.0 as isize
        {
            return self.last_app_hwnd;
        }
        let hwnd = HWND(raw_fg as *mut c_void);
        let mut cls_buf = [0u16; 64];
        let len = unsafe { GetClassNameW(hwnd, &mut cls_buf) };
        if len > 0 {
            let cls = String::from_utf16_lossy(&cls_buf[..len as usize]);
            if matches!(
                cls.as_str(),
                "WinThemeDockWindow" | "WinThemeDockBackdrop" | "#32768" | "#32769"
            ) {
                return self.last_app_hwnd;
            }
        }
        if is_desktop_or_shell_window(raw_fg) {
            return 0;
        }
        raw_fg
    }

    fn refresh_real_app_menus(&mut self, target_hwnd: isize) {
        if let Some(snap) = try_read_win32_hmenu(target_hwnd) {
            self.real_menu = Some(snap);
            self.pending_uia_hwnd = 0;
            return;
        }
        self.real_menu = None;
        if target_hwnd == 0 {
            self.pending_uia_hwnd = 0;
            return;
        }
        if target_hwnd != self.pending_uia_hwnd {
            self.pending_uia_hwnd = target_hwnd;
            if let Some(ref worker) = self.probe_worker {
                worker.request_uia_probe(target_hwnd);
            }
        }
    }

    fn repaint_with_cached_sensors(&mut self) {
        let Some(sensors) = self.last_sensors.clone() else {
            return;
        };
        let mon = primary_monitor_rect();
        let width = (mon.right - mon.left).max(640);
        self.width = width;
        let tray = self.last_tray_items.clone();
        self.present_bar_contents(mon.left, mon.top, width, &sensors, &tray);
        self.hover_dirty = false;
    }

    fn present_bar_contents(
        &mut self,
        dst_x: i32,
        dst_y: i32,
        width: i32,
        sensors: &TopBarSensors,
        tray_items: &[TrayEntry],
    ) {
        let Some(ref d2d) = self.d2d else {
            return;
        };
        let titles: Vec<String> = self
            .real_menu
            .as_ref()
            .filter(|snap| snap.target_hwnd == self.last_app_hwnd)
            .map(|snap| snap.headers.iter().map(|h| h.title.clone()).collect())
            .unwrap_or_default();

        let show_controls = self.last_app_hwnd != 0
            && !is_desktop_or_shell_window(self.last_app_hwnd)
            && unsafe { IsWindow(HWND(self.last_app_hwnd as *mut c_void)) }.as_bool();
        let target_is_zoomed = show_controls
            && unsafe { IsZoomed(HWND(self.last_app_hwnd as *mut c_void)) }.as_bool();

        let rendered = d2d.render_and_present(MenuBarRenderParams {
            hwnd: self.front_hwnd,
            dst_x,
            dst_y,
            width,
            height: MENUBAR_HEIGHT_PX,
            is_dark: self.last_bar_light_ink,
            accent_colorref: self.last_accent,
            hover_x: self.hover_x,
            sensors,
            app_icon: self.app_icon.as_deref(),
            menu_titles: &titles,
            tray_items,
            show_window_controls: show_controls,
            target_is_zoomed,
        });
        self.hit_boxes = rendered.hit_boxes;
        self.left_cluster_right = rendered.left_cluster_right;
        self.status_cluster_left = rendered.status_cluster_left;
        self.last_glyph_pixels = rendered.painted_pixels;
    }

    fn is_clickable_at(&self, local_x: i32) -> bool {
        self.hit_boxes
            .iter()
            .any(|hb| local_x >= hb.left && local_x <= hb.right)
    }

    fn handle_click(&mut self, local_x: i32, right_click: bool) {
        let Some(hit) = self
            .hit_boxes
            .iter()
            .find(|hb| local_x >= hb.left && local_x <= hb.right)
            .cloned()
        else {
            return;
        };

        let mon = primary_monitor_rect();
        let anchor_x = mon.left + hit.left;
        let anchor_y = mon.top + MENUBAR_HEIGHT_PX;

        match hit.action {
            TopBarHitAction::TrayIcon(entry) => {
                let mut pt = POINT::default();
                unsafe {
                    let _ = GetCursorPos(&mut pt);
                }
                dispatch_tray_click(&entry, right_click, pt.x, pt.y);
            }
            TopBarHitAction::StatusFlyout => {
                if !right_click {
                    trigger_quick_settings_flyout();
                }
            }
            TopBarHitAction::SystemLogo => {
                if right_click {
                    trigger_start_menu();
                } else {
                    show_system_logo_popup(
                        self.popup_hwnd,
                        self.last_app_hwnd,
                        anchor_x,
                        anchor_y,
                        self.last_is_dark,
                    );
                }
            }
            TopBarHitAction::ActiveAppWindowMenu => {
                if !right_click {
                    show_active_app_popup(
                        self.popup_hwnd,
                        self.last_app_hwnd,
                        anchor_x,
                        anchor_y,
                        self.last_is_dark,
                    );
                }
            }
            TopBarHitAction::RealMenuHeader(idx) => {
                if !right_click {
                    self.handle_real_menu_header_click(idx, anchor_x, anchor_y);
                }
            }
            TopBarHitAction::WindowMinimize => {
                if !right_click {
                    self.dispatch_active_window_action(1);
                }
            }
            TopBarHitAction::WindowFullscreen => {
                if !right_click {
                    self.dispatch_active_window_action(2);
                    self.repaint_with_cached_sensors();
                }
            }
            TopBarHitAction::WindowClose => {
                if !right_click {
                    self.dispatch_active_window_action(3);
                }
            }
        }
    }

    fn dispatch_active_window_action(&self, kind: u8) {
        if self.last_app_hwnd == 0 || is_desktop_or_shell_window(self.last_app_hwnd) {
            return;
        }
        let target = HWND(self.last_app_hwnd as *mut c_void);
        if !unsafe { IsWindow(target) }.as_bool() {
            return;
        }
        match kind {
            1 => unsafe {
                let _ = ShowWindowAsync(target, SW_MINIMIZE);
            },
            2 => unsafe {
                let cmd = if IsZoomed(target).as_bool() {
                    SW_RESTORE
                } else {
                    SW_MAXIMIZE
                };
                let _ = ShowWindowAsync(target, cmd);
                let _ = SetForegroundWindow(target);
            },
            _ => unsafe {
                let _ = PostMessageW(target, WM_SYSCOMMAND, WPARAM(SC_CLOSE as usize), LPARAM(0));
            },
        }
    }

    fn handle_real_menu_header_click(&self, idx: usize, anchor_x: i32, anchor_y: i32) {
        let Some(ref snap) = self.real_menu else {
            return;
        };
        let Some(header) = snap.headers.get(idx) else {
            return;
        };
        let Some(ref worker) = self.probe_worker else {
            return;
        };

        match snap.source {
            AppMenuSourceKind::Win32Hmenu => {
                if header.win32_submenu != 0 {
                    worker.request_hmenu_popup(HmenuPopupRequest {
                        target_hwnd: snap.target_hwnd,
                        top_hmenu: snap.top_hmenu,
                        sub_hmenu: header.win32_submenu,
                        header_index: header.index,
                        anchor_x,
                        anchor_y,
                        is_dark: self.last_is_dark,
                    });
                } else if header.win32_cmd_id != 0 {
                    worker.dispatch_hmenu_command(
                        snap.target_hwnd,
                        snap.top_hmenu,
                        PopupDispatchTarget {
                            orig_menu: snap.top_hmenu,
                            pos: header.index,
                            cmd_id: header.win32_cmd_id,
                            notify_by_pos: false,
                            submenu_index: 0,
                        },
                    );
                }
            }
            AppMenuSourceKind::UiaMenuBar => {
                worker.trigger_uia_header(snap.target_hwnd, header.index, header.title.clone());
            }
        }
    }
}

impl Drop for MenuBarController {
    fn drop(&mut self) {
        drop(self.probe_worker.take());
        if !self.popup_hwnd.0.is_null() {
            unsafe {
                let _ = DestroyWindow(self.popup_hwnd);
            }
        }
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

unsafe extern "system" fn menubar_front_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) };
    if ptr != 0 {
        let controller = unsafe { &mut *(ptr as *mut MenuBarController) };
        match msg {
            WM_SETCURSOR => {
                let over = controller.hover_x.is_some_and(|x| controller.is_clickable_at(x));
                return apply_shell_cursor(over);
            }
            WM_NCACTIVATE => return LRESULT(1),
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE),
            WM_DISPLAYCHANGE => {
                controller.display_dirty = true;
            }
            WM_APP_MENU_READY => {
                let target_hwnd = lparam.0;
                if target_hwnd == controller.last_app_hwnd {
                    let next = controller
                        .probe_worker
                        .as_ref()
                        .and_then(|w| w.take_snapshot_for(target_hwnd));
                    if next.is_some() {
                        controller.real_menu = next;
                        controller.repaint_with_cached_sensors();
                    }
                }
                return LRESULT(0);
            }
            WM_APP_SHOW_HMENU_POPUP => {
                if lparam.0 != 0 {
                    let payload = unsafe { Box::from_raw(lparam.0 as *mut HmenuPopupPayload) };
                    if payload.target_hwnd == controller.last_app_hwnd {
                        if let Some(target) = show_hmenu_popup_menu(controller.popup_hwnd, &payload) {
                            if let Some(ref worker) = controller.probe_worker {
                                worker.dispatch_hmenu_command(
                                    payload.target_hwnd,
                                    payload.top_hmenu,
                                    target,
                                );
                            }
                        }
                    }
                }
                return LRESULT(0);
            }
            WM_MOUSEMOVE => {
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                track_mouse_leave(hwnd);
                if controller.hover_x != Some(x) {
                    controller.hover_x = Some(x);
                    controller.repaint_with_cached_sensors();
                }
            }
            WM_MOUSELEAVE => {
                if controller.hover_x.is_some() {
                    controller.hover_x = None;
                    controller.repaint_with_cached_sensors();
                }
            }
            WM_LBUTTONUP => {
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                controller.handle_click(x, false);
                return LRESULT(0);
            }
            WM_RBUTTONUP => {
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                controller.handle_click(x, true);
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
