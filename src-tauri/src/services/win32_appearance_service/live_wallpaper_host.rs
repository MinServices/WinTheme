use std::net::{SocketAddr, TcpStream};
use std::process::{Child, Command};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use tauri::Manager;

use crate::domain::WinThemeError;

const LIVE_WINDOW_LABEL: &str = "desktop-wallpaper";

static WORKER_PROC: OnceLock<Mutex<Option<Child>>> = OnceLock::new();

fn worker_slot() -> &'static Mutex<Option<Child>> {
    WORKER_PROC.get_or_init(|| Mutex::new(None))
}

/// Spawns the detached live-wallpaper worker process if not already running (non-blocking for main UI).
pub fn apply_live_wallpaper_on_desktop(player_url: &str) -> Result<(), WinThemeError> {
    let parsed_url: tauri::Url = player_url
        .parse()
        .map_err(|e| WinThemeError::InvalidInput(format!("invalid wallpaper player url: {e}")))?;
    let _ = &parsed_url;

    let mut guard = worker_slot()
        .lock()
        .map_err(|_| WinThemeError::Win32("worker mutex poisoned".to_string()))?;

    if let Some(child) = guard.as_mut() {
        if matches!(child.try_wait(), Ok(None)) {
            return Ok(());
        }
    }

    let exe = std::env::current_exe()
        .map_err(|e| WinThemeError::Win32(format!("resolve current exe failed: {e}")))?;

    let mut cmd = Command::new(exe);
    cmd.arg("--live-wallpaper-worker").arg(player_url);

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let child = cmd
        .spawn()
        .map_err(|e| WinThemeError::Win32(format!("spawn live wallpaper worker failed: {e}")))?;
    *guard = Some(child);
    Ok(())
}

/// Stops any active live-wallpaper worker process when switching back to a static image or exiting.
pub fn stop_live_wallpaper_on_desktop() {
    let Ok(mut guard) = worker_slot().lock() else {
        return;
    };
    let Some(mut child) = guard.take() else {
        return;
    };
    let _ = child.kill();
    let _ = child.wait();
}

/// Runs inside `--live-wallpaper-worker <player_url>` to host a borderless WebView2 layer inside `Progman`/`WorkerW`.
pub fn run_live_wallpaper_worker_mode(player_url: &str) -> Result<(), WinThemeError> {
    let parsed_url: tauri::Url = player_url
        .parse()
        .map_err(|e| WinThemeError::InvalidInput(format!("invalid worker url: {e}")))?;
    let server_port = parsed_url.port();

    tauri::Builder::default()
        .setup(move |app| {
            let (vx, vy, vw, vh) = query_virtual_screen_bounds();
            let win = tauri::WebviewWindowBuilder::new(
                app,
                LIVE_WINDOW_LABEL,
                tauri::WebviewUrl::External(parsed_url),
            )
            .title("WinTheme Desktop Layer")
            .decorations(false)
            .resizable(false)
            .skip_taskbar(true)
            .focused(false)
            .visible(false)
            .position(f64::from(vx), f64::from(vy))
            .inner_size(f64::from(vw), f64::from(vh))
            .build()?;

            #[cfg(windows)]
            if let Ok(raw) = win.hwnd() {
                let hwnd_val = raw.0 as isize;
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    worker_lifecycle_loop(handle, hwnd_val, server_port);
                });
            }

            #[cfg(not(windows))]
            let _ = (&win, server_port);

            Ok(())
        })
        .on_window_event(|window, event| {
            if matches!(
                event,
                tauri::WindowEvent::CloseRequested { .. } | tauri::WindowEvent::Destroyed
            ) {
                window.app_handle().exit(0);
            }
        })
        .run(tauri::generate_context!())
        .map_err(|e| WinThemeError::Win32(format!("worker event loop error: {e}")))
}

#[cfg(windows)]
fn worker_lifecycle_loop(app: tauri::AppHandle, hwnd_val: isize, server_port: Option<u16>) {
    for delay_ms in [220u64, 400, 750] {
        std::thread::sleep(Duration::from_millis(delay_ms));
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            let _ = &handle;
            let _ = attach_hwnd_to_windows_desktop(hwnd_val);
        });
    }

    let Some(port) = server_port else {
        return;
    };
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    loop {
        std::thread::sleep(Duration::from_millis(1_500));
        if TcpStream::connect_timeout(&addr, Duration::from_millis(800)).is_err() {
            app.exit(0);
            break;
        }
    }
}

#[cfg(windows)]
fn query_virtual_screen_bounds() -> (i32, i32, i32, i32) {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
        SM_YVIRTUALSCREEN,
    };
    unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1920),
            GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1080),
        )
    }
}

#[cfg(not(windows))]
fn query_virtual_screen_bounds() -> (i32, i32, i32, i32) {
    (0, 0, 1920, 1080)
}

#[cfg(windows)]
fn attach_hwnd_to_windows_desktop(hwnd_val: isize) -> Result<(), WinThemeError> {
    use core::ffi::c_void;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, RECT, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowExW, FindWindowW, GetWindowLongPtrW, GetWindowRect, SendMessageTimeoutW,
        SetLayeredWindowAttributes, SetParent, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE,
        GWL_STYLE, HWND_BOTTOM, HWND_TOP, LWA_ALPHA, SMTO_NORMAL, SWP_FRAMECHANGED,
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, WS_CAPTION, WS_CHILD,
        WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
        WS_EX_TRANSPARENT, WS_POPUP, WS_THICKFRAME, WS_VISIBLE,
    };

    let hwnd = HWND(hwnd_val as *mut c_void);
    let progman_w: Vec<u16> = "Progman\0".encode_utf16().collect();
    let progman = unsafe { FindWindowW(PCWSTR(progman_w.as_ptr()), PCWSTR::null()) }
        .map_err(|e| WinThemeError::Win32(format!("FindWindowW(Progman) failed: {e}")))?;
    if progman.0.is_null() {
        return Err(WinThemeError::Win32("Progman handle is null".to_string()));
    }

    unsafe {
        let _ = SendMessageTimeoutW(
            progman,
            0x052C,
            WPARAM(0x000D),
            LPARAM(0x0001),
            SMTO_NORMAL,
            1_000,
            None,
        );
    }

    let (vx, vy, vw, vh) = query_virtual_screen_bounds();
    let def_view_w: Vec<u16> = "SHELLDLL_DefView\0".encode_utf16().collect();
    let worker_w: Vec<u16> = "WorkerW\0".encode_utf16().collect();
    let def_view_in_progman = unsafe {
        FindWindowExW(
            progman,
            HWND::default(),
            PCWSTR(def_view_w.as_ptr()),
            PCWSTR::null(),
        )
    }
    .ok()
    .filter(|h| !h.0.is_null());

    let (target_host, insert_after, push_worker_bottom) =
        if let Some(def_view) = def_view_in_progman {
            let child_worker = unsafe {
                FindWindowExW(progman, HWND::default(), PCWSTR(worker_w.as_ptr()), PCWSTR::null())
            }
            .ok()
            .filter(|h| !h.0.is_null());
            (progman, def_view, child_worker)
        } else {
            let classic = find_classic_worker_w(progman);
            (classic, HWND_TOP, None)
        };

    unsafe {
        let cur_style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        let strip_mask = (WS_POPUP.0 | WS_CAPTION.0 | WS_THICKFRAME.0) as isize;
        let add_style = (WS_CHILD.0 | WS_VISIBLE.0 | WS_CLIPSIBLINGS.0 | WS_CLIPCHILDREN.0) as isize;
        SetWindowLongPtrW(hwnd, GWL_STYLE, (cur_style & !strip_mask) | add_style);

        let cur_ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let next_ex = cur_ex
            | (WS_EX_LAYERED.0 | WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0 | WS_EX_TRANSPARENT.0)
                as isize;
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next_ex);
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);

        let _ = SetParent(hwnd, target_host);

        let mut host_rect = RECT::default();
        let (rel_x, rel_y) = if GetWindowRect(target_host, &mut host_rect).is_ok() {
            (vx - host_rect.left, vy - host_rect.top)
        } else {
            (0, 0)
        };

        let _ = SetWindowPos(
            hwnd,
            insert_after,
            rel_x,
            rel_y,
            vw,
            vh,
            SWP_FRAMECHANGED | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );

        if let Some(bg_worker) = push_worker_bottom {
            let _ = SetWindowPos(
                bg_worker,
                HWND_BOTTOM,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }

        resize_direct_child_windows(hwnd, vw, vh);
    }

    Ok(())
}

#[cfg(windows)]
unsafe fn resize_direct_child_windows(parent: windows::Win32::Foundation::HWND, width: i32, height: i32) {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowExW, SetWindowPos, HWND_TOP, SWP_NOACTIVATE, SWP_SHOWWINDOW,
    };

    let mut child = HWND::default();
    while let Ok(next) = FindWindowExW(parent, child, PCWSTR::null(), PCWSTR::null()) {
        if next.0.is_null() {
            break;
        }
        let _ = SetWindowPos(
            next,
            HWND_TOP,
            0,
            0,
            width,
            height,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        child = next;
    }
}

#[cfg(windows)]
fn find_classic_worker_w(progman: windows::Win32::Foundation::HWND) -> windows::Win32::Foundation::HWND {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, FindWindowExW};

    unsafe extern "system" fn enum_desktop_proc(top: HWND, out_ptr: LPARAM) -> BOOL {
        let def_view_w: Vec<u16> = "SHELLDLL_DefView\0".encode_utf16().collect();
        let Ok(def_view) =
            FindWindowExW(top, HWND::default(), PCWSTR(def_view_w.as_ptr()), PCWSTR::null())
        else {
            return BOOL(1);
        };
        if def_view.0.is_null() {
            return BOOL(1);
        }
        let worker_w: Vec<u16> = "WorkerW\0".encode_utf16().collect();
        if let Ok(sibling) =
            FindWindowExW(HWND::default(), top, PCWSTR(worker_w.as_ptr()), PCWSTR::null())
        {
            if !sibling.0.is_null() {
                let target = &mut *(out_ptr.0 as *mut HWND);
                *target = sibling;
                return BOOL(0);
            }
        }
        BOOL(1)
    }

    let mut worker = HWND::default();
    unsafe {
        let _ = EnumWindows(
            Some(enum_desktop_proc),
            LPARAM(&mut worker as *mut HWND as isize),
        );
    }
    if !worker.0.is_null() {
        return worker;
    }
    progman
}
