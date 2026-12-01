#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod dock;
mod glass_compositor;
mod menubar;
mod sentinel;
mod taskbar_host;
mod window_injector;

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, GetLastError, BOOL, ERROR_ALREADY_EXISTS, HANDLE};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, MsgWaitForMultipleObjects, PeekMessageW, TranslateMessage, MSG, PM_NOREMOVE,
    PM_REMOVE, QS_ALLINPUT, WM_QUIT,
};
use wintheme_ipc::emergency_restore::{
    perform_emergency_shell_restore, perform_taskbar_and_workarea_restore_only,
};
use wintheme_ipc::security_acl::OwnedSharedRegion;
use wintheme_ipc::shm_contract::{
    WinThemeHookMap, WinThemeShellState, HOOK_MAP_MAPPING_NAME, SHELL_STATE_MAPPING_NAME,
    SHELL_WAKE_EVENT_NAME,
};

use dock::dock_renderer::FIXED_DOCK_ICON_PX;
use dock::dock_window::DockController;
use glass_compositor::backdrop_host::{should_use_live_glass_backdrop, CompositorRuntime};
use menubar::menubar_window::{MenuBarController, MENUBAR_HEIGHT_PX};
use sentinel::{spawn_sentinel_thread, unix_epoch_ms};
use taskbar_host::taskbar_hider::TaskbarHideGuard;
use taskbar_host::tray_proxy::{TrayIconRegistry, TrayProxyHost};
use taskbar_host::work_area::{
    apply_work_area_rect, compute_reserved_work_area, primary_monitor_rect, WorkAreaReservation,
};
use window_injector::hook_dispatcher::WindowHookDispatcher;

fn parse_parent_pid() -> u32 {
    let args: Vec<String> = std::env::args().collect();
    if let Some(pos) = args.iter().position(|a| a == "--parent-pid") {
        return args
            .get(pos + 1)
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(0);
    }
    0
}

fn is_battery_or_transparency_restricted() -> (bool, bool, bool) {
    let mut pwr = SYSTEM_POWER_STATUS::default();
    let on_bat = unsafe { GetSystemPowerStatus(&mut pwr) }.is_ok()
        && (pwr.ACLineStatus == 0 || (pwr.SystemStatusFlag & 1) != 0);
    let game = unsafe { SHQueryUserNotificationState() }
        .map(|s| s == QUNS_RUNNING_D3D_FULL_SCREEN)
        .unwrap_or(false);

    let subkey: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0"
        .encode_utf16()
        .collect();
    let val_name: Vec<u16> = "EnableTransparency\0".encode_utf16().collect();
    let mut val = 1u32;
    let mut cb = core::mem::size_of::<u32>() as u32;
    let ok = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            PCWSTR(val_name.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut val as *mut u32).cast::<core::ffi::c_void>()),
            Some(&mut cb),
        )
    };
    let transparency_on = ok.0 != 0 || val != 0;
    (on_bat, game, transparency_on)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--self-test") {
        run_self_test();
        return;
    }
    let parent_pid = parse_parent_pid();
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let mut init_msg = MSG::default();
        let _ = PeekMessageW(&mut init_msg, None, 0, 0, PM_NOREMOVE);
    }
    run_shell_runtime(parent_pid);
    unsafe { CoUninitialize() };
}

struct ShellWorkerMutex(HANDLE);
impl Drop for ShellWorkerMutex {
    fn drop(&mut self) {
        if !self.0.is_invalid() && !self.0 .0.is_null() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

fn acquire_shell_singleton_mutex() -> Option<ShellWorkerMutex> {
    let name: Vec<u16> = "Local\\WinThemeShellSingleton_v1\0".encode_utf16().collect();
    for _ in 0..24 {
        let Ok(h) = (unsafe { CreateMutexW(None, false, PCWSTR(name.as_ptr())) }) else {
            return None;
        };
        if unsafe { GetLastError() } != ERROR_ALREADY_EXISTS {
            return Some(ShellWorkerMutex(h));
        }
        unsafe {
            let _ = CloseHandle(h);
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    None
}

fn spawn_hook_dispatcher_thread(
    shutdown: Arc<AtomicBool>,
    active_hooks: Arc<AtomicU32>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let Ok(hook_shm) =
            OwnedSharedRegion::create_or_open(HOOK_MAP_MAPPING_NAME, &WinThemeHookMap::default())
        else {
            return;
        };
        let mut dispatcher = WindowHookDispatcher::new();
        while !shutdown.load(Ordering::Relaxed) {
            let hm = hook_shm.read();
            dispatcher.reconcile_and_attach(&hm);
            active_hooks.store(dispatcher.active_count(), Ordering::Relaxed);
            std::thread::sleep(std::time::Duration::from_millis(220));
        }
        active_hooks.store(0, Ordering::Relaxed);
    })
}

fn run_shell_runtime(parent_pid: u32) {
    let Some(_singleton_guard) = acquire_shell_singleton_mutex() else {
        return;
    };
    let Ok(compositor) = CompositorRuntime::initialize_on_current_thread() else {
        return;
    };

    let Ok(mut shell_shm) = OwnedSharedRegion::create_or_open(
        SHELL_STATE_MAPPING_NAME,
        &WinThemeShellState::default(),
    ) else {
        return;
    };
    let Ok(mut hook_shm) =
        OwnedSharedRegion::create_or_open(HOOK_MAP_MAPPING_NAME, &WinThemeHookMap::default())
    else {
        return;
    };

    let tray_registry = Arc::new(Mutex::new(TrayIconRegistry::default()));
    let mut dock_ctrl = DockController::create(&compositor);
    if let Some(ref mut d) = dock_ctrl {
        d.register_self_ptr();
    }
    let mut bar_ctrl = MenuBarController::create(&compositor, Arc::clone(&tray_registry));
    if let Some(ref mut b) = bar_ctrl {
        b.register_self_ptr();
    }

    let ui_hwnd = dock_ctrl.as_ref().map(|d| d.hwnd_u64()).unwrap_or(0);
    let shutdown = Arc::new(AtomicBool::new(false));
    let active_hooks = Arc::new(AtomicU32::new(0));
    let sentinel_handle = spawn_sentinel_thread(parent_pid, ui_hwnd, Arc::clone(&shutdown));
    let hook_handle = spawn_hook_dispatcher_thread(Arc::clone(&shutdown), Arc::clone(&active_hooks));

    let mut tray_proxy: Option<TrayProxyHost> = None;
    let mut hide_guard: Option<TaskbarHideGuard> = None;

    let wake_evt = create_wake_event();
    let mut last_seq = 0u32;
    let mut was_shell_active = false;
    let mut last_dock_hwnd = 0u64;
    let mut last_bar_hwnd = 0u64;
    let mut last_policy_ms = 0u64;
    let mut cached_policy = is_battery_or_transparency_restricted();
    let start = std::time::Instant::now();

    loop {
        if shutdown.load(Ordering::Relaxed) {
            break;
        }
        let mut msg = MSG::default();
        while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
            if msg.message == WM_QUIT {
                shutdown.store(true, Ordering::SeqCst);
                break;
            }
            unsafe {
                let _ = TranslateMessage(&msg);
                let _ = DispatchMessageW(&msg);
            }
        }
        if shutdown.load(Ordering::Relaxed) {
            break;
        }

        let st = shell_shm.read();
        if st.emergency_restore_requested != 0 {
            break;
        }
        let seq_changed = st.config_seq != last_seq;
        last_seq = st.config_seq;

        let elapsed = start.elapsed().as_millis() as u64;
        if seq_changed || elapsed.saturating_sub(last_policy_ms) >= 2_000 {
            last_policy_ms = elapsed;
            cached_policy = is_battery_or_transparency_restricted();
        }
        let (_on_bat, game_busy, transp_on) = cached_policy;
        let live_glass = should_use_live_glass_backdrop(
            st.anti_freeze_guard != 0,
            false,
            game_busy && st.game_mode_auto_pause != 0,
            transp_on,
        );

        let active_shell = st.shell_enabled != 0;
        let just_enabled = active_shell && !was_shell_active;
        let force_relayout = seq_changed || just_enabled;
        let hm = hook_shm.read();

        if active_shell {
            was_shell_active = true;
            if hide_guard.is_none() {
                hide_guard = Some(TaskbarHideGuard::engage());
            }
            if tray_proxy.is_none() {
                tray_proxy = TrayProxyHost::start(Arc::clone(&tray_registry));
            }
            if force_relayout || elapsed.saturating_sub(last_policy_ms) < 50 {
                if let Some(ref g) = hide_guard {
                    g.enforce_tick();
                }
            }
            if let Some(ref mut tp) = tray_proxy {
                tp.keep_topmost(elapsed);
            }
            if force_relayout {
                let mon = primary_monitor_rect();
                let wa = compute_reserved_work_area(
                    mon,
                    WorkAreaReservation {
                        dock_position: st.dock_position,
                        dock_icon_size_px: FIXED_DOCK_ICON_PX,
                        dock_reserved: st.dock_auto_hide == 0 && st.dock_smart_hide == 0,
                        menubar_height_px: if st.top_menubar_enabled != 0 {
                            MENUBAR_HEIGHT_PX
                        } else {
                            0
                        },
                    },
                );
                apply_work_area_rect(wa);
                hook_shm.write_hook_workarea(wa.top, wa.bottom, wa.left, wa.right);
            }

            if let Some(ref mut d) = dock_ctrl {
                d.update_frame(&compositor, &st, live_glass, elapsed, force_relayout);
                last_dock_hwnd = d.hwnd_u64();
            }
            if let Some(ref mut b) = bar_ctrl {
                if st.top_menubar_enabled != 0 {
                    b.update_frame(&compositor, &st, live_glass, elapsed, force_relayout);
                    last_bar_hwnd = b.hwnd_u64();
                } else {
                    b.hide();
                    last_bar_hwnd = 0;
                }
            }
        } else {
            if let Some(ref mut d) = dock_ctrl {
                d.hide();
            }
            if let Some(ref b) = bar_ctrl {
                b.hide();
            }
            drop(tray_proxy.take());
            drop(hide_guard.take());
            if was_shell_active {
                was_shell_active = false;
                perform_taskbar_and_workarea_restore_only();
            }
            last_dock_hwnd = 0;
            last_bar_hwnd = 0;
            if hm.workarea_bottom_px != 0 || hm.workarea_right_px != 0 {
                hook_shm.write_hook_workarea(0, 0, 0, 0);
            }
        }

        // Write ONLY worker telemetry fields so host configuration fields in SHM can never be clobbered.
        shell_shm.write_shell_telemetry(
            active_hooks.load(Ordering::Relaxed),
            last_dock_hwnd,
            last_bar_hwnd,
            unix_epoch_ms(),
        );

        let sleep_ms = if dock_ctrl.as_ref().is_some_and(DockController::is_animating) {
            15
        } else {
            120
        };
        wait_for_events_or_timeout(wake_evt, sleep_ms);
    }

    drop(tray_proxy);
    drop(hide_guard);
    drop(bar_ctrl);
    drop(dock_ctrl);
    let final_hook = hook_shm.read();
    if was_shell_active {
        if final_hook.hook_enabled != 0 {
            perform_taskbar_and_workarea_restore_only();
        } else {
            perform_emergency_shell_restore();
        }
    }
    shutdown.store(true, Ordering::SeqCst);
    let _ = hook_handle.join();
    let _ = sentinel_handle.join();
    if let Some(h) = wake_evt {
        unsafe {
            let _ = windows::Win32::Foundation::CloseHandle(h);
        }
    }
}

fn run_self_test() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let mut init_msg = MSG::default();
        let _ = PeekMessageW(&mut init_msg, None, 0, 0, PM_NOREMOVE);
    }
    {
        let compositor = CompositorRuntime::initialize_on_current_thread()
            .expect("CompositorRuntime::initialize_on_current_thread");
        let tray_registry = Arc::new(Mutex::new(TrayIconRegistry::default()));
        let mut dock_ctrl = DockController::create(&compositor).expect("DockController::create");
        dock_ctrl.register_self_ptr();
        let mut bar_ctrl =
            MenuBarController::create(&compositor, tray_registry).expect("MenuBarController::create");
        bar_ctrl.register_self_ptr();

        let st = WinThemeShellState {
            shell_enabled: 1,
            top_menubar_enabled: 1,
            is_dark: 0,
            glass_frost: 25,
            ..WinThemeShellState::default()
        };
        dock_ctrl.update_frame(&compositor, &st, true, 100, true);
        bar_ctrl.update_frame(&compositor, &st, true, 100, true);

        let hold_ms = std::env::var("WINTHEME_SELFTEST_MS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(250)
            .min(5_000);
        let mut msg = MSG::default();
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(hold_ms);
        while std::time::Instant::now() < deadline {
            while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
                unsafe {
                    let _ = TranslateMessage(&msg);
                    let _ = DispatchMessageW(&msg);
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(16));
        }

        let (d_comp, d_host, d_back_vis, d_front_vis, d_rect) = dock_ctrl.diagnostic_summary();
        let (b_comp, b_host, b_back_vis, b_front_vis, b_rect, b_glyphs) =
            bar_ctrl.diagnostic_summary();
        println!(
            "DOCK comp={d_comp} host_attr={d_host} back_vis={d_back_vis} front_vis={d_front_vis} rect=({},{},{},{})",
            d_rect.left, d_rect.top, d_rect.right, d_rect.bottom
        );
        println!(
            "BAR  comp={b_comp} host_attr={b_host} back_vis={b_back_vis} front_vis={b_front_vis} glyphs={b_glyphs} rect=({},{},{},{})",
            b_rect.left, b_rect.top, b_rect.right, b_rect.bottom
        );
        assert!(d_comp && d_back_vis && d_front_vis);
        assert!(b_comp && b_back_vis && b_front_vis && b_glyphs > 200);
        assert!(b_rect.right > b_rect.left && b_rect.bottom == MENUBAR_HEIGHT_PX);
    }
    unsafe { CoUninitialize() };
}

fn create_wake_event() -> Option<windows::Win32::Foundation::HANDLE> {
    use windows::Win32::System::Threading::CreateEventW;
    let wide: Vec<u16> = SHELL_WAKE_EVENT_NAME
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe { CreateEventW(None, BOOL(0), BOOL(0), PCWSTR(wide.as_ptr())) }.ok()
}

fn wait_for_events_or_timeout(
    wake_evt: Option<windows::Win32::Foundation::HANDLE>,
    timeout_ms: u32,
) {
    let handles = match wake_evt {
        Some(h) => [h],
        None => {
            unsafe {
                let _ = MsgWaitForMultipleObjects(None, false, timeout_ms, QS_ALLINPUT);
            }
            return;
        }
    };
    unsafe {
        let _ = MsgWaitForMultipleObjects(Some(&handles), false, timeout_ms, QS_ALLINPUT);
    }
}
