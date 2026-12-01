use std::time::Duration;

use wintheme_ipc::emergency_restore::perform_emergency_shell_restore;
use wintheme_ipc::security_acl::OwnedSharedRegion;
use wintheme_ipc::shm_contract::{WinThemeHookMap, WinThemeShellState, HOOK_MAP_MAPPING_NAME, SHELL_STATE_MAPPING_NAME};

/// Dedicated watchdog process entrypoint: restores Taskbar/WorkArea/Chrome if parent exits unexpectedly.
pub fn run_shell_watchdog_mode(parent_pid: u32) {
    #[cfg(windows)]
    {
        if parent_pid == 0 {
            return;
        }
        wait_for_parent_exit(parent_pid);
        clear_shm_and_restore();
    }
    #[cfg(not(windows))]
    {
        let _ = (parent_pid, Duration::from_millis(10));
    }
}

/// Spawns a background thread listening for global `Ctrl+Alt+Shift+F11` emergency shell recovery hotkey.
pub fn spawn_emergency_hotkey_listener() {
    #[cfg(windows)]
    {
        std::thread::spawn(|| {
            use windows::Win32::UI::Input::KeyboardAndMouse::{
                RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL,
                MOD_SHIFT, VK_F11,
            };
            use windows::Win32::UI::WindowsAndMessaging::{GetMessageW, MSG, WM_HOTKEY};

            const HOTKEY_ID: i32 = 0x5754;
            let mods = HOT_KEY_MODIFIERS(MOD_CONTROL.0 | MOD_ALT.0 | MOD_SHIFT.0);
            if unsafe { RegisterHotKey(None, HOTKEY_ID, mods, u32::from(VK_F11.0)) }.is_err() {
                return;
            }
            let mut msg = MSG::default();
            while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
                if msg.message == WM_HOTKEY && msg.wParam.0 == HOTKEY_ID as usize {
                    clear_shm_and_restore();
                }
            }
            unsafe {
                let _ = UnregisterHotKey(None, HOTKEY_ID);
            }
        });
    }
}

fn clear_shm_and_restore() {
    if let Ok(mut shm) = OwnedSharedRegion::create_or_open(
        SHELL_STATE_MAPPING_NAME,
        &WinThemeShellState::default(),
    ) {
        let mut st = shm.read();
        st.shell_enabled = 0;
        st.chrome_hook_enabled = 0;
        st.emergency_restore_requested = 1;
        shm.write(&st);
    }
    if let Ok(mut hook_shm) =
        OwnedSharedRegion::create_or_open(HOOK_MAP_MAPPING_NAME, &WinThemeHookMap::default())
    {
        let mut hm = hook_shm.read();
        hm.hook_enabled = 0;
        hm.generation = hm.generation.saturating_add(1);
        hook_shm.write(&hm);
    }
    perform_emergency_shell_restore();
}

#[cfg(windows)]
fn wait_for_parent_exit(parent_pid: u32) {
    use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};

    let Ok(proc_handle) = (unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, parent_pid) }) else {
        return;
    };
    loop {
        let wait = unsafe { WaitForSingleObject(proc_handle, 500) };
        if wait == WAIT_OBJECT_0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    unsafe {
        let _ = CloseHandle(proc_handle);
    }
}
