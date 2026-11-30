/// Detects whether a fullscreen application, game, or presentation mode is currently active.
pub fn is_fullscreen_or_game_active() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::UI::Shell::{
            SHQueryUserNotificationState, QUNS_BUSY, QUNS_PRESENTATION_MODE,
            QUNS_RUNNING_D3D_FULL_SCREEN,
        };
        let Ok(state) = (unsafe { SHQueryUserNotificationState() }) else {
            return false;
        };
        if state == QUNS_RUNNING_D3D_FULL_SCREEN || state == QUNS_PRESENTATION_MODE {
            return true;
        }
        if state == QUNS_BUSY {
            return is_foreground_borderless_fullscreen();
        }
        false
    }
    #[cfg(not(windows))]
    {
        false
    }
}

#[cfg(windows)]
fn is_foreground_borderless_fullscreen() -> bool {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, GetDesktopWindow, GetForegroundWindow, GetShellWindow, GetSystemMetrics,
        GetWindowLongW, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
        GWL_STYLE, SM_CXSCREEN, SM_CYSCREEN, WS_CAPTION,
    };

    const SHELL_CLASSES: [&str; 9] = [
        "Progman",
        "WorkerW",
        "Shell_TrayWnd",
        "Shell_SecondaryTrayWnd",
        "Windows.UI.Core.CoreWindow",
        "XamlExplorerHostIslandWindow",
        "ApplicationFrameWindow",
        "MultitaskingViewFrame",
        "ForegroundStaging",
    ];

    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.0.is_null() {
        return false;
    }
    let desktop = unsafe { GetDesktopWindow() };
    let shell = unsafe { GetShellWindow() };
    if hwnd == desktop || hwnd == shell {
        return false;
    }
    if !unsafe { IsWindowVisible(hwnd) }.as_bool() || unsafe { IsIconic(hwnd) }.as_bool() {
        return false;
    }

    let mut fg_pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut fg_pid)) };
    if fg_pid == 0 || fg_pid == std::process::id() {
        return false;
    }

    let mut class_buf = [0u16; 64];
    let class_len = unsafe { GetClassNameW(hwnd, &mut class_buf) };
    if class_len > 0 {
        let class_name = String::from_utf16_lossy(&class_buf[..class_len as usize]);
        if SHELL_CLASSES.contains(&class_name.as_str()) {
            return false;
        }
    }

    let style = unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as u32;
    if (style & WS_CAPTION.0) == WS_CAPTION.0 {
        return false;
    }

    let mut rc = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut rc) }.is_err() {
        return false;
    }
    let screen_w = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    let screen_h = unsafe { GetSystemMetrics(SM_CYSCREEN) };
    screen_w > 0 && screen_h > 0 && rc.left <= 0 && rc.top <= 0 && rc.right >= screen_w && rc.bottom >= screen_h
}

/// Detects whether Windows is running on DC battery power or has Battery Saver enabled.
pub fn is_on_battery_power() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
        let mut status = SYSTEM_POWER_STATUS::default();
        if unsafe { GetSystemPowerStatus(&mut status) }.is_err() {
            return false;
        }
        status.ACLineStatus == 0 || (status.SystemStatusFlag & 1) != 0
    }
    #[cfg(not(windows))]
    {
        false
    }
}
