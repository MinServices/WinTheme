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
        state == QUNS_BUSY || state == QUNS_RUNNING_D3D_FULL_SCREEN || state == QUNS_PRESENTATION_MODE
    }
    #[cfg(not(windows))]
    {
        false
    }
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
