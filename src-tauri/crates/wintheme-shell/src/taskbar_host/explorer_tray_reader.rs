use core::ffi::c_void;

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, BOOL, HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows::Win32::System::Memory::{
    VirtualAllocEx, VirtualFreeEx, MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_OPERATION, PROCESS_VM_READ,
};
use windows::Win32::UI::Controls::{TBSTATE_HIDDEN, TB_BUTTONCOUNT, TB_GETBUTTON, TB_GETBUTTONTEXTW};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, FindWindowExW, GetClassNameW, GetWindowThreadProcessId, SendMessageTimeoutW,
    SMTO_ABORTIFHUNG,
};

use super::tray_proxy::{clone_icon_safe, TrayEntry};

const MAX_TOOLBAR_BUTTONS: usize = 128;
const TBBUTTON64_SIZE: usize = 32;
const TRAYDATA64_SIZE: usize = 32;
const REMOTE_TIP_U16_LEN: usize = 128;
const REMOTE_BUF_BYTES: usize = 64 + REMOTE_TIP_U16_LEN * 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RawTbButton64 {
    pub id_command: i32,
    pub fs_state: u8,
    pub dw_data: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RawTrayData64 {
    pub hwnd: isize,
    pub uid: u32,
    pub callback_msg: u32,
    pub hicon: isize,
}

/// Decodes a 64-bit `TBBUTTON` struct read from `ToolbarWindow32` inside `explorer.exe`.
pub(crate) fn parse_tbbutton_64(bytes: &[u8]) -> Option<RawTbButton64> {
    if bytes.len() < TBBUTTON64_SIZE {
        return None;
    }
    let id_command = i32::from_le_bytes(bytes[4..8].try_into().ok()?);
    let fs_state = bytes[8];
    let dw_data = u64::from_le_bytes(bytes[16..24].try_into().ok()?) as usize;
    Some(RawTbButton64 {
        id_command,
        fs_state,
        dw_data,
    })
}

/// Decodes Explorer's `TRAYDATA` struct pointed to by `TBBUTTON::dwData` on 64-bit Windows.
pub(crate) fn parse_traydata_64(bytes: &[u8]) -> Option<RawTrayData64> {
    if bytes.len() < TRAYDATA64_SIZE {
        return None;
    }
    let hwnd = u64::from_le_bytes(bytes[0..8].try_into().ok()?) as isize;
    let uid = u32::from_le_bytes(bytes[8..12].try_into().ok()?);
    let callback_msg = u32::from_le_bytes(bytes[12..16].try_into().ok()?);
    let hicon = u64::from_le_bytes(bytes[24..32].try_into().ok()?) as isize;
    Some(RawTrayData64 {
        hwnd,
        uid,
        callback_msg,
        hicon,
    })
}

struct RemoteMemGuard {
    process: HANDLE,
    remote_ptr: *mut c_void,
}

impl RemoteMemGuard {
    fn open_for_pid(pid: u32) -> Option<Self> {
        let process = unsafe {
            OpenProcess(
                PROCESS_VM_OPERATION | PROCESS_VM_READ | PROCESS_QUERY_LIMITED_INFORMATION,
                false,
                pid,
            )
        }
        .ok()?;
        let remote_ptr = unsafe {
            VirtualAllocEx(
                process,
                None,
                REMOTE_BUF_BYTES,
                MEM_COMMIT | MEM_RESERVE,
                PAGE_READWRITE,
            )
        };
        if remote_ptr.is_null() {
            unsafe {
                let _ = CloseHandle(process);
            }
            return None;
        }
        Some(Self {
            process,
            remote_ptr,
        })
    }

    fn read_slice(&self, addr: usize, dst: &mut [u8]) -> bool {
        if addr == 0 {
            return false;
        }
        let mut read = 0usize;
        unsafe {
            ReadProcessMemory(
                self.process,
                addr as *const c_void,
                dst.as_mut_ptr().cast::<c_void>(),
                dst.len(),
                Some(&mut read),
            )
        }
        .is_ok()
            && read == dst.len()
    }
}

impl Drop for RemoteMemGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = VirtualFreeEx(self.process, self.remote_ptr, 0, MEM_RELEASE);
            let _ = CloseHandle(self.process);
        }
    }
}

/// Harvests already-registered tray icons from Explorer's `ToolbarWindow32` notification/overflow areas.
pub fn collect_explorer_tray_entries() -> Vec<TrayEntry> {
    if core::mem::size_of::<usize>() != 8 {
        return Vec::new();
    }
    let self_pid = std::process::id();
    let mut out = Vec::new();
    for toolbar in find_explorer_tray_toolbars(self_pid) {
        read_toolbar_entries(toolbar, self_pid, &mut out);
    }
    out
}

fn find_explorer_tray_toolbars(self_pid: u32) -> Vec<HWND> {
    let mut toolbars = Vec::new();
    for cls in ["Shell_TrayWnd\0", "NotifyIconOverflowWindow\0"] {
        let wide: Vec<u16> = cls.encode_utf16().collect();
        let mut cursor = HWND::default();
        while let Ok(top) =
            unsafe { FindWindowExW(None, cursor, PCWSTR(wide.as_ptr()), PCWSTR::null()) }
        {
            if top.0.is_null() {
                break;
            }
            cursor = top;
            let mut pid = 0u32;
            unsafe { GetWindowThreadProcessId(top, Some(&mut pid)) };
            if pid == 0 || pid == self_pid || !is_explorer_pid(pid) {
                continue;
            }
            collect_child_toolbars(top, &mut toolbars);
        }
    }
    toolbars
}

fn collect_child_toolbars(parent: HWND, out: &mut Vec<HWND>) {
    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let mut cls = [0u16; 64];
        let len = unsafe { GetClassNameW(hwnd, &mut cls) };
        if len > 0 && String::from_utf16_lossy(&cls[..len as usize]) == "ToolbarWindow32" {
            let out = unsafe { &mut *(lparam.0 as *mut Vec<HWND>) };
            if !out.contains(&hwnd) {
                out.push(hwnd);
            }
        }
        BOOL(1)
    }
    let _ = unsafe { EnumChildWindows(parent, Some(enum_proc), LPARAM(out as *mut Vec<HWND> as isize)) };
}

fn read_toolbar_entries(toolbar: HWND, self_pid: u32, out: &mut Vec<TrayEntry>) {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(toolbar, Some(&mut pid)) };
    if pid == 0 || pid == self_pid || !is_explorer_pid(pid) {
        return;
    }

    let mut count_res = 0usize;
    let sent = unsafe {
        SendMessageTimeoutW(
            toolbar,
            TB_BUTTONCOUNT,
            WPARAM(0),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            100,
            Some(&mut count_res),
        )
    };
    if sent.0 == 0 || count_res == 0 {
        return;
    }

    let Some(mem) = RemoteMemGuard::open_for_pid(pid) else {
        return;
    };
    let count = count_res.min(MAX_TOOLBAR_BUTTONS);
    let mut tb_bytes = [0u8; TBBUTTON64_SIZE];
    let mut tray_bytes = [0u8; TRAYDATA64_SIZE];

    for idx in 0..count {
        let mut ok_res = 0usize;
        let msg_ok = unsafe {
            SendMessageTimeoutW(
                toolbar,
                TB_GETBUTTON,
                WPARAM(idx),
                LPARAM(mem.remote_ptr as isize),
                SMTO_ABORTIFHUNG,
                80,
                Some(&mut ok_res),
            )
        };
        if msg_ok.0 == 0 || ok_res == 0 || !mem.read_slice(mem.remote_ptr as usize, &mut tb_bytes) {
            continue;
        }
        let Some(tb) = parse_tbbutton_64(&tb_bytes) else {
            continue;
        };
        if (u32::from(tb.fs_state) & TBSTATE_HIDDEN) != 0 {
            continue;
        }
        if !mem.read_slice(tb.dw_data, &mut tray_bytes) {
            continue;
        }
        let Some(td) = parse_traydata_64(&tray_bytes) else {
            continue;
        };
        if td.hwnd == 0
            || out
                .iter()
                .any(|e| e.target_hwnd == td.hwnd && e.uid == td.uid)
        {
            continue;
        }
        let tip = read_toolbar_tip(toolbar, &mem, tb.id_command);
        let cloned = clone_icon_safe(td.hicon);
        out.push(TrayEntry {
            target_hwnd: td.hwnd,
            uid: td.uid,
            callback_msg: td.callback_msg,
            hicon: cloned,
            icon_seq: u64::from(cloned != 0),
            tip,
            hidden: false,
            version: 3,
            guid: [0u8; 16],
        });
    }
}

fn read_toolbar_tip(toolbar: HWND, mem: &RemoteMemGuard, cmd_id: i32) -> String {
    let tip_remote = (mem.remote_ptr as usize) + 64;
    let mut len_res = 0usize;
    let ok = unsafe {
        SendMessageTimeoutW(
            toolbar,
            TB_GETBUTTONTEXTW,
            WPARAM(cmd_id as usize),
            LPARAM(tip_remote as isize),
            SMTO_ABORTIFHUNG,
            60,
            Some(&mut len_res),
        )
    };
    if ok.0 == 0 || (len_res as isize) <= 0 {
        return String::new();
    }
    let char_count = len_res.min(REMOTE_TIP_U16_LEN - 1);
    let mut raw_u16 = [0u8; REMOTE_TIP_U16_LEN * 2];
    let byte_slice = &mut raw_u16[..char_count * 2];
    if !mem.read_slice(tip_remote, byte_slice) {
        return String::new();
    }
    let wide: Vec<u16> = byte_slice
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|&ch| ch != 0)
        .collect();
    String::from_utf16_lossy(&wide)
}

fn is_explorer_pid(pid: u32) -> bool {
    let Ok(proc_h) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else {
        return false;
    };
    let mut buf = [0u16; 320];
    let mut len = buf.len() as u32;
    let ok = unsafe {
        QueryFullProcessImageNameW(
            proc_h,
            PROCESS_NAME_FORMAT(0),
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
    };
    unsafe {
        let _ = CloseHandle(proc_h);
    }
    if ok.is_err() || len == 0 {
        return false;
    }
    let exe = String::from_utf16_lossy(&buf[..len as usize]).to_ascii_lowercase();
    exe.ends_with("\\explorer.exe")
}
