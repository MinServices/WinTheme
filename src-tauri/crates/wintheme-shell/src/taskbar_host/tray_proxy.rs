use std::sync::{Arc, Mutex};

use windows::core::PCWSTR;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    NIF_GUID, NIF_ICON, NIF_MESSAGE, NIF_STATE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NIM_SETVERSION, NIN_SELECT, NIS_HIDDEN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, CopyIcon, CreateWindowExW, DefWindowProcW, DestroyIcon,
    DestroyWindow, FindWindowExW, GetWindowLongPtrW, GetWindowThreadProcessId, PostMessageW,
    RegisterClassW, SendMessageTimeoutW, SetWindowLongPtrW, SetWindowPos, CREATESTRUCTW,
    GWLP_USERDATA, HICON, HWND_TOPMOST, SMTO_ABORTIFHUNG, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    WM_COMMAND, WM_CONTEXTMENU, WM_COPYDATA, WM_CREATE, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_NCDESTROY, WM_RBUTTONDOWN, WM_RBUTTONUP, WNDCLASSW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP,
};
use wintheme_ipc::emergency_restore::broadcast_taskbar_created_nonblocking;

const SHELL_TRAY_SIGNATURE: u32 = 0x3475_3423;

#[repr(C, packed(4))]
#[derive(Clone, Copy)]
pub struct NotifyIconData32 {
    pub cb_size: u32,
    pub hwnd: u32,
    pub u_id: u32,
    pub u_flags: u32,
    pub u_callback_message: u32,
    pub h_icon: u32,
    pub sz_tip: [u16; 128],
    pub dw_state: u32,
    pub dw_state_mask: u32,
    pub sz_info: [u16; 256],
    pub u_version: u32,
    pub sz_info_title: [u16; 64],
    pub dw_info_flags: u32,
    pub guid_item: [u8; 16],
    pub h_balloon_icon: u32,
}

#[repr(C, packed(4))]
#[derive(Clone, Copy)]
pub struct ShellTrayDataPacket {
    pub dw_signature: u32,
    pub dw_message: u32,
    pub nid: NotifyIconData32,
}

#[derive(Clone)]
pub struct TrayEntry {
    pub target_hwnd: isize,
    pub uid: u32,
    pub callback_msg: u32,
    pub hicon: isize,
    pub icon_seq: u64,
    pub tip: String,
    pub hidden: bool,
    pub version: u32,
    pub guid: [u8; 16],
}

#[derive(Default)]
pub struct TrayIconRegistry {
    pub entries: Vec<TrayEntry>,
    pub revision: u64,
}

impl TrayIconRegistry {
    pub fn apply_packet(&mut self, msg: u32, nid: &NotifyIconData32) -> bool {
        const MSG_ADD: u32 = NIM_ADD.0;
        const MSG_MODIFY: u32 = NIM_MODIFY.0;
        const MSG_DELETE: u32 = NIM_DELETE.0;
        const MSG_SETVERSION: u32 = NIM_SETVERSION.0;
        let idx = self.find_index(nid);
        match msg {
            MSG_ADD => {
                if let Some(i) = idx {
                    Self::update_entry(&mut self.entries[i], nid);
                } else {
                    self.insert_entry(nid);
                }
                self.revision = self.revision.saturating_add(1);
                true
            }
            MSG_MODIFY => {
                if let Some(i) = idx {
                    Self::update_entry(&mut self.entries[i], nid);
                    self.revision = self.revision.saturating_add(1);
                    true
                } else if (nid.u_flags & NIF_ICON.0) != 0 && nid.h_icon != 0 {
                    self.insert_entry(nid);
                    self.revision = self.revision.saturating_add(1);
                    true
                } else {
                    false
                }
            }
            MSG_DELETE => {
                let Some(i) = idx else {
                    return false;
                };
                let removed = self.entries.remove(i);
                destroy_icon_safe(removed.hicon);
                self.revision = self.revision.saturating_add(1);
                true
            }
            MSG_SETVERSION => {
                let Some(i) = idx else {
                    return false;
                };
                self.entries[i].version = nid.u_version;
                self.revision = self.revision.saturating_add(1);
                true
            }
            _ => false,
        }
    }

    pub fn prune_dead_windows(&mut self) {
        use windows::Win32::UI::WindowsAndMessaging::IsWindow;
        let before = self.entries.len();
        let mut i = 0;
        while i < self.entries.len() {
            let hwnd = HWND(self.entries[i].target_hwnd as *mut core::ffi::c_void);
            if !hwnd.0.is_null() && unsafe { IsWindow(hwnd) }.as_bool() {
                i += 1;
            } else {
                let removed = self.entries.remove(i);
                destroy_icon_safe(removed.hicon);
            }
        }
        if self.entries.len() != before {
            self.revision = self.revision.saturating_add(1);
        }
    }

    fn insert_entry(&mut self, nid: &NotifyIconData32) {
        let mut entry = TrayEntry {
            target_hwnd: nid.hwnd as isize,
            uid: nid.u_id,
            callback_msg: 0,
            hicon: 0,
            icon_seq: 0,
            tip: String::new(),
            hidden: false,
            version: 3,
            guid: [0u8; 16],
        };
        Self::update_entry(&mut entry, nid);
        self.entries.push(entry);
    }

    fn find_index(&self, nid: &NotifyIconData32) -> Option<usize> {
        let has_guid = (nid.u_flags & NIF_GUID.0) != 0 && nid.guid_item.iter().any(|&b| b != 0);
        self.entries.iter().position(|e| {
            (has_guid && e.guid == nid.guid_item)
                || (e.target_hwnd == nid.hwnd as isize && e.uid == nid.u_id)
        })
    }

    fn update_entry(entry: &mut TrayEntry, nid: &NotifyIconData32) {
        if (nid.u_flags & NIF_MESSAGE.0) != 0 {
            entry.callback_msg = nid.u_callback_message;
        }
        if (nid.u_flags & NIF_ICON.0) != 0 {
            destroy_icon_safe(entry.hicon);
            entry.hicon = clone_icon_safe(nid.h_icon as isize);
            entry.icon_seq = entry.icon_seq.saturating_add(1);
        }
        if (nid.u_flags & NIF_TIP.0) != 0 {
            let tip_copy = nid.sz_tip;
            let len = tip_copy.iter().position(|&c| c == 0).unwrap_or(tip_copy.len());
            entry.tip = String::from_utf16_lossy(&tip_copy[..len]);
        }
        if (nid.u_flags & NIF_STATE.0) != 0 && (nid.dw_state_mask & NIS_HIDDEN.0) != 0 {
            entry.hidden = (nid.dw_state & NIS_HIDDEN.0) != 0;
        }
        if (nid.u_flags & NIF_GUID.0) != 0 {
            entry.guid = nid.guid_item;
        }
    }
}

impl Drop for TrayIconRegistry {
    fn drop(&mut self) {
        for item in self.entries.drain(..) {
            destroy_icon_safe(item.hicon);
        }
    }
}

pub fn build_callback_lparam(version: u32, event_msg: u32, uid: u32) -> LPARAM {
    if version >= 4 {
        let packed = (event_msg & 0xFFFF) | ((uid & 0xFFFF) << 16);
        LPARAM(packed as isize)
    } else {
        LPARAM(event_msg as isize)
    }
}

pub fn dispatch_tray_click(entry: &TrayEntry, right_click: bool, screen_x: i32, screen_y: i32) {
    let hwnd = HWND(entry.target_hwnd as *mut core::ffi::c_void);
    if hwnd.0.is_null() || entry.callback_msg == 0 {
        return;
    }
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    if pid != 0 {
        unsafe {
            let _ = AllowSetForegroundWindow(pid);
        }
    }
    let wparam = if entry.version >= 4 {
        WPARAM(((screen_x as u32 & 0xFFFF) | ((screen_y as u32 & 0xFFFF) << 16)) as usize)
    } else {
        WPARAM(entry.uid as usize)
    };
    let events: &[u32] = if right_click {
        &[WM_RBUTTONDOWN, WM_RBUTTONUP, WM_CONTEXTMENU]
    } else {
        &[WM_LBUTTONDOWN, WM_LBUTTONUP, NIN_SELECT]
    };
    for &ev in events {
        let lp = build_callback_lparam(entry.version, ev, entry.uid);
        unsafe {
            let _ = PostMessageW(hwnd, entry.callback_msg, wparam, lp);
        }
    }
}

/// Topmost hidden `Shell_TrayWnd` proxy intercepting `WM_COPYDATA` tray events safely.
pub struct TrayProxyHost {
    proxy_hwnd: HWND,
    state_ptr: *mut Arc<Mutex<TrayIconRegistry>>,
    last_topmost_ms: u64,
}

impl TrayProxyHost {
    pub fn start(registry: Arc<Mutex<TrayIconRegistry>>) -> Option<Self> {
        let hinst: HINSTANCE = unsafe { GetModuleHandleW(None) }.ok()?.into();
        let cls_name: Vec<u16> = "Shell_TrayWnd\0".encode_utf16().collect();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proxy_wnd_proc),
            hInstance: hinst,
            lpszClassName: PCWSTR(cls_name.as_ptr()),
            ..Default::default()
        };
        let _ = unsafe { RegisterClassW(&wc) };

        let state_ptr = Box::into_raw(Box::new(Arc::clone(&registry)));
        let Ok(hwnd) = (unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                PCWSTR(cls_name.as_ptr()),
                PCWSTR::null(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                hinst,
                Some(state_ptr.cast::<core::ffi::c_void>()),
            )
        }) else {
            unsafe { drop(Box::from_raw(state_ptr)) };
            return None;
        };

        broadcast_taskbar_created_nonblocking();
        Some(Self {
            proxy_hwnd: hwnd,
            state_ptr,
            last_topmost_ms: 0,
        })
    }

    pub fn keep_topmost(&mut self, now_tick_ms: u64) {
        if now_tick_ms.saturating_sub(self.last_topmost_ms) < 2_000 {
            return;
        }
        self.last_topmost_ms = now_tick_ms;
        if !self.proxy_hwnd.0.is_null() {
            unsafe {
                let _ = SetWindowPos(
                    self.proxy_hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
    }
}

impl Drop for TrayProxyHost {
    fn drop(&mut self) {
        if !self.proxy_hwnd.0.is_null() {
            unsafe {
                let _ = SetWindowLongPtrW(self.proxy_hwnd, GWLP_USERDATA, 0);
                let _ = DestroyWindow(self.proxy_hwnd);
            }
        }
        if !self.state_ptr.is_null() {
            unsafe { drop(Box::from_raw(self.state_ptr)) };
            self.state_ptr = core::ptr::null_mut();
        }
        broadcast_taskbar_created_nonblocking();
    }
}

unsafe extern "system" fn proxy_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_CREATE {
        let cs = unsafe { &*(lparam.0 as *const CREATESTRUCTW) };
        unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize) };
        return LRESULT(0);
    }
    if msg == WM_NCDESTROY {
        unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) };
        return LRESULT(0);
    }
    if msg == WM_COPYDATA && lparam.0 != 0 {
        let cds = unsafe { &*(lparam.0 as *const COPYDATASTRUCT) };
        if cds.dwData == 1
            && cds.cbData as usize >= core::mem::size_of::<ShellTrayDataPacket>()
            && !cds.lpData.is_null()
        {
            let pkt = unsafe { *(cds.lpData as *const ShellTrayDataPacket) };
            let sig = pkt.dw_signature;
            if sig == SHELL_TRAY_SIGNATURE {
                let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) };
                if ptr != 0 {
                    let reg = unsafe { &*(ptr as *const Arc<Mutex<TrayIconRegistry>>) };
                    if let Ok(mut guard) = reg.lock() {
                        let _ = guard.apply_packet(pkt.dw_message, &pkt.nid);
                    }
                }
            }
        }
        return forward_to_explorer_tray(hwnd, msg, wparam, lparam);
    }
    if msg == WM_COMMAND {
        return forward_to_explorer_tray(hwnd, msg, wparam, lparam);
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn forward_to_explorer_tray(proxy_hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let explorer = find_explorer_tray(proxy_hwnd);
    if explorer.0.is_null() {
        return LRESULT(0);
    }
    let mut res = 0usize;
    let _ = unsafe {
        SendMessageTimeoutW(
            explorer,
            msg,
            wparam,
            lparam,
            SMTO_ABORTIFHUNG,
            150,
            Some(&mut res),
        )
    };
    LRESULT(res as isize)
}

fn find_explorer_tray(exclude: HWND) -> HWND {
    let cls: Vec<u16> = "Shell_TrayWnd\0".encode_utf16().collect();
    let mut curr = HWND::default();
    while let Ok(next) = unsafe { FindWindowExW(None, curr, PCWSTR(cls.as_ptr()), PCWSTR::null()) } {
        if next.0.is_null() {
            break;
        }
        if next != exclude {
            return next;
        }
        curr = next;
    }
    HWND::default()
}

fn clone_icon_safe(raw_hicon: isize) -> isize {
    if raw_hicon == 0 {
        return 0;
    }
    let h = HICON(raw_hicon as *mut core::ffi::c_void);
    unsafe { CopyIcon(h) }.map(|c| c.0 as isize).unwrap_or(0)
}

fn destroy_icon_safe(raw_hicon: isize) {
    if raw_hicon == 0 {
        return;
    }
    let h = HICON(raw_hicon as *mut core::ffi::c_void);
    unsafe {
        let _ = DestroyIcon(h);
    }
}
