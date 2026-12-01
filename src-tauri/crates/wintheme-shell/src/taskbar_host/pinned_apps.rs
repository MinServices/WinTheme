use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;

use windows::Win32::Foundation::{BOOL, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetAncestor, GetClassNameW, GetWindow, GetWindowLongPtrW, GetWindowTextW,
    GetWindowThreadProcessId, IsHungAppWindow, IsIconic, IsWindowVisible, SendMessageTimeoutW,
    GA_ROOTOWNER, GWL_EXSTYLE, GW_OWNER, HICON, ICON_BIG, ICON_SMALL2, SMTO_ABORTIFHUNG, WM_GETICON,
    WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
};

use super::dock_icon_loader::{
    resolve_cached_hicon_bitmap, resolve_cached_path_bitmap, DockIconBitmap,
};

#[derive(Debug, Clone)]
pub struct DockAppItem {
    pub key: String,
    pub title: String,
    pub launch_path: Option<PathBuf>,
    pub hwnds: Vec<isize>,
    pub icon_bitmap: Option<Arc<DockIconBitmap>>,
    pub is_pinned: bool,
    pub is_active: bool,
}

/// Scans shortcuts in `%APPDATA%\Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar`.
pub fn load_pinned_taskbar_shortcuts() -> Vec<DockAppItem> {
    let Ok(appdata) = std::env::var("APPDATA") else {
        return Vec::new();
    };
    let dir = PathBuf::from(appdata)
        .join("Microsoft")
        .join("Internet Explorer")
        .join("Quick Launch")
        .join("User Pinned")
        .join("TaskBar");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let is_lnk = path
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"));
        if !is_lnk {
            continue;
        }
        let title = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("App")
            .to_string();
        let icon_bitmap = resolve_cached_path_bitmap(&path);
        items.push(DockAppItem {
            key: format!("pin:{}", title.to_ascii_lowercase()),
            title,
            launch_path: Some(path),
            hwnds: Vec::new(),
            icon_bitmap,
            is_pinned: true,
            is_active: false,
        });
    }
    items
}

/// Enumerates visible taskbar-eligible windows and merges them cleanly with pinned items.
pub fn collect_dock_items(foreground_hwnd: isize) -> Vec<DockAppItem> {
    let mut items = load_pinned_taskbar_shortcuts();
    let running = enumerate_taskbar_windows(foreground_hwnd);
    for (exe_key, title, hwnd, icon_bitmap, exe_path, is_fg) in running {
        if let Some(existing) = items.iter_mut().find(|item| {
            item.key == format!("app:{exe_key}")
                || item.title.eq_ignore_ascii_case(exe_key.trim_end_matches(".exe"))
        }) {
            existing.hwnds.push(hwnd);
            if is_fg {
                existing.is_active = true;
            }
            if existing.icon_bitmap.is_none() {
                existing.icon_bitmap = icon_bitmap;
            }
            continue;
        }
        items.push(DockAppItem {
            key: format!("app:{exe_key}"),
            title,
            launch_path: exe_path.map(PathBuf::from),
            hwnds: vec![hwnd],
            icon_bitmap,
            is_pinned: false,
            is_active: is_fg,
        });
    }
    items
}

fn enumerate_taskbar_windows(
    foreground_hwnd: isize,
) -> Vec<(String, String, isize, Option<Arc<DockIconBitmap>>, Option<String>, bool)> {
    struct State {
        self_pid: u32,
        fg: isize,
        seen: HashSet<isize>,
        out: Vec<(String, String, isize, Option<Arc<DockIconBitmap>>, Option<String>, bool)>,
    }
    let mut state = State {
        self_pid: std::process::id(),
        fg: foreground_hwnd,
        seen: HashSet::new(),
        out: Vec::new(),
    };
    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let st = unsafe { &mut *(lparam.0 as *mut State) };
        let raw = hwnd.0 as isize;
        if !st.seen.insert(raw) || !is_taskbar_eligible(hwnd, st.self_pid) {
            return BOOL(1);
        }
        let title = read_window_text(hwnd);
        if title.is_empty() {
            return BOOL(1);
        }
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        let exe_path = query_exe_path(pid);
        let exe_name = exe_path
            .as_deref()
            .and_then(|p| std::path::Path::new(p).file_name().and_then(|s| s.to_str()))
            .unwrap_or("app.exe")
            .to_ascii_lowercase();
        let icon_bitmap = resolve_window_icon_nonblocking(hwnd, &exe_name, exe_path.as_deref());
        st.out
            .push((exe_name, title, raw, icon_bitmap, exe_path, raw == st.fg));
        BOOL(1)
    }
    let ptr = (&mut state as *mut State) as isize;
    let _ = unsafe { EnumWindows(Some(enum_proc), LPARAM(ptr)) };
    state.out
}

fn is_taskbar_eligible(hwnd: HWND, self_pid: u32) -> bool {
    if !unsafe { IsWindowVisible(hwnd) }.as_bool() {
        return false;
    }
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    if pid == 0 || pid == self_pid {
        return false;
    }
    let mut cloaked = 0u32;
    let cloaked_ok = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&mut cloaked as *mut u32).cast::<core::ffi::c_void>(),
            core::mem::size_of::<u32>() as u32,
        )
    }
    .is_ok();
    if cloaked_ok && cloaked != 0 {
        return false;
    }

    let ex = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32;
    if (ex & WS_EX_TOOLWINDOW.0) != 0 && (ex & WS_EX_APPWINDOW.0) == 0 {
        return false;
    }
    if (ex & WS_EX_APPWINDOW.0) == 0 {
        let owner = unsafe { GetWindow(hwnd, GW_OWNER) };
        if owner.is_ok_and(|o| !o.0.is_null()) {
            return false;
        }
        let root = unsafe { GetAncestor(hwnd, GA_ROOTOWNER) };
        if !root.0.is_null() && root != hwnd && !unsafe { IsIconic(hwnd) }.as_bool() {
            return false;
        }
    }

    let mut cls = [0u16; 64];
    let len = unsafe { GetClassNameW(hwnd, &mut cls) };
    if len > 0 {
        let cname = String::from_utf16_lossy(&cls[..len as usize]);
        if matches!(
            cname.as_str(),
            "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Progman" | "WorkerW"
        ) {
            return false;
        }
    }
    true
}

fn resolve_window_icon_nonblocking(
    hwnd: HWND,
    exe_name: &str,
    exe_path: Option<&str>,
) -> Option<Arc<DockIconBitmap>> {
    if let Some(p) = exe_path {
        if let Some(bmp) = resolve_cached_path_bitmap(&PathBuf::from(p)) {
            return Some(bmp);
        }
    }
    if !unsafe { IsHungAppWindow(hwnd) }.as_bool() {
        for kind in [ICON_BIG, ICON_SMALL2] {
            let mut result = 0usize;
            let ok = unsafe {
                SendMessageTimeoutW(
                    hwnd,
                    WM_GETICON,
                    WPARAM(kind as usize),
                    LPARAM(0),
                    SMTO_ABORTIFHUNG,
                    15,
                    Some(&mut result),
                )
            };
            if ok.0 != 0 && result != 0 {
                let hicon = HICON(result as *mut core::ffi::c_void);
                if let Some(bmp) = resolve_cached_hicon_bitmap(exe_name, hicon) {
                    return Some(bmp);
                }
            }
        }
    }
    None
}

fn query_exe_path(pid: u32) -> Option<String> {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };

    let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut buf = [0u16; 520];
    let mut len = buf.len() as u32;
    let ok = unsafe {
        QueryFullProcessImageNameW(h, PROCESS_NAME_FORMAT(0), PWSTR(buf.as_mut_ptr()), &mut len)
    };
    unsafe {
        let _ = CloseHandle(h);
    }
    if ok.is_ok() && len > 0 {
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    } else {
        None
    }
}

fn read_window_text(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let len = unsafe { GetWindowTextW(hwnd, &mut buf) };
    if len <= 0 {
        String::new()
    } else {
        String::from_utf16_lossy(&buf[..len as usize]).trim().to_string()
    }
}
