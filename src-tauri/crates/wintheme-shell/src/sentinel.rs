use core::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, WAIT_OBJECT_0, WPARAM};
use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
use windows::Win32::UI::WindowsAndMessaging::{SendMessageTimeoutW, SMTO_NORMAL, WM_NULL};
use wintheme_ipc::emergency_restore::perform_emergency_shell_restore;

/// Spawns the 250ms background UI sentinel and parent-process death guard.
pub fn spawn_sentinel_thread(
    parent_pid: u32,
    ui_hwnd: u64,
    shutdown_flag: Arc<AtomicBool>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let parent_handle = if parent_pid != 0 {
            unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, parent_pid) }.ok()
        } else {
            None
        };

        while !shutdown_flag.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(250));
            if let Some(ph) = parent_handle {
                let wait = unsafe { WaitForSingleObject(ph, 0) };
                if wait == WAIT_OBJECT_0 {
                    perform_emergency_shell_restore();
                    shutdown_flag.store(true, Ordering::SeqCst);
                    break;
                }
            }

            let hwnd = HWND(ui_hwnd as usize as *mut c_void);
            if !hwnd.0.is_null() {
                let mut res = 0usize;
                let ok = unsafe {
                    SendMessageTimeoutW(
                        hwnd,
                        WM_NULL,
                        WPARAM(0),
                        LPARAM(0),
                        SMTO_NORMAL,
                        1000,
                        Some(&mut res),
                    )
                };
                if ok.0 == 0 {
                    eprintln!("[wintheme-shell][sentinel] UI thread stall detected (>= 1000ms)");
                }
            }
        }

        if let Some(ph) = parent_handle {
            unsafe {
                let _ = CloseHandle(ph);
            }
        }
    })
}

pub fn unix_epoch_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
