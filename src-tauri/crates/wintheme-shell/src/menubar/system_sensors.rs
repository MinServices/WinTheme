use windows::Win32::Foundation::HWND;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eMultimedia, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_A,
    VK_LWIN,
};

#[derive(Debug, Clone)]
pub struct TopBarSensors {
    pub clock_hhmm: String,
    pub battery_pct: Option<u8>,
    pub ac_connected: bool,
    pub volume_pct: Option<u8>,
    pub muted: bool,
    pub foreground_app: String,
}

pub fn read_system_sensors_for_window(fg_hwnd: HWND) -> TopBarSensors {
    let st = unsafe { GetLocalTime() };
    let clock_hhmm = format!("{:02}:{:02}", st.wHour, st.wMinute);

    let mut pwr = SYSTEM_POWER_STATUS::default();
    let (battery_pct, ac_connected) = if unsafe { GetSystemPowerStatus(&mut pwr) }.is_ok() {
        let pct = if pwr.BatteryLifePercent <= 100 {
            Some(pwr.BatteryLifePercent)
        } else {
            None
        };
        (pct, pwr.ACLineStatus == 1)
    } else {
        (None, true)
    };

    let (volume_pct, muted) = read_master_volume();
    let foreground_app = resolve_foreground_app_name(fg_hwnd);

    TopBarSensors {
        clock_hhmm,
        battery_pct,
        ac_connected,
        volume_pct,
        muted,
        foreground_app,
    }
}

fn read_master_volume() -> (Option<u8>, bool) {
    use core::cell::RefCell;
    thread_local! {
        static ENUMERATOR: RefCell<Option<IMMDeviceEnumerator>> = const { RefCell::new(None) };
    }
    let enumerator = ENUMERATOR.with(|cell| {
        let mut borrow = cell.borrow_mut();
        if borrow.is_none() {
            *borrow = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.ok();
        }
        borrow.clone()
    });
    let Some(enumerator) = enumerator else {
        return (None, false);
    };
    let Ok(device) = (unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) }) else {
        return (None, false);
    };
    let Ok(endpoint): Result<IAudioEndpointVolume, _> =
        (unsafe { device.Activate(CLSCTX_ALL, None) })
    else {
        return (None, false);
    };
    let scalar = unsafe { endpoint.GetMasterVolumeLevelScalar() }.unwrap_or(0.0);
    let muted = unsafe { endpoint.GetMute() }
        .map(|b| b.as_bool())
        .unwrap_or(false);
    let pct = (scalar * 100.0).round().clamp(0.0, 100.0) as u8;
    (Some(pct), muted)
}

fn resolve_foreground_app_name(hwnd: HWND) -> String {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;

    if hwnd.0.is_null() {
        return "Desktop".to_string();
    }
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    if pid == 0 {
        return "Desktop".to_string();
    }
    let Ok(h) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else {
        return "Desktop".to_string();
    };
    let mut buf = [0u16; 260];
    let mut len = buf.len() as u32;
    let ok = unsafe {
        QueryFullProcessImageNameW(h, PROCESS_NAME_FORMAT(0), PWSTR(buf.as_mut_ptr()), &mut len)
    };
    unsafe {
        let _ = CloseHandle(h);
    }
    if ok.is_err() || len == 0 {
        return "Desktop".to_string();
    }
    let path = String::from_utf16_lossy(&buf[..len as usize]);
    let stem = std::path::Path::new(&path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Desktop");
    let mut chars = stem.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
        None => "Desktop".to_string(),
    }
}

/// Sends `Win+A` to open Windows Quick Settings (Wi-Fi / Volume / Battery flyout) safely.
pub fn trigger_quick_settings_flyout() {
    send_vk_combo(&[VK_LWIN, VK_A]);
}

/// Sends `Win` key to open Start Menu / Search cleanly.
pub fn trigger_start_menu() {
    send_vk_combo(&[VK_LWIN]);
}

fn send_vk_combo(keys: &[VIRTUAL_KEY]) {
    let mut inputs = Vec::with_capacity(keys.len() * 2);
    for &vk in keys {
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    ..Default::default()
                },
            },
        });
    }
    for &vk in keys.iter().rev() {
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    dwFlags: KEYEVENTF_KEYUP,
                    ..Default::default()
                },
            },
        });
    }
    unsafe {
        let _ = SendInput(&inputs, core::mem::size_of::<INPUT>() as i32);
    }
}
