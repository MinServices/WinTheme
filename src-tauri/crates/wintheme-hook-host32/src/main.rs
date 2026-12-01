#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use core::ffi::c_void;
use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{BOOL, CloseHandle, HANDLE, HMODULE, HWND, LPARAM, WAIT_OBJECT_0, WPARAM};
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::System::LibraryLoader::{GetModuleFileNameW, GetProcAddress, LoadLibraryW};
use windows::Win32::System::ProcessStatus::{
    EnumProcessModulesEx, GetModuleBaseNameW, LIST_MODULES_ALL,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, IsWow64Process, OpenProcess, OpenProcessToken, QueryFullProcessImageNameW,
    WaitForSingleObject, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_SYNCHRONIZE, PROCESS_VM_READ,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, EnumWindows, GetClassNameW, GetWindowThreadProcessId, IsHungAppWindow,
    IsWindow, IsWindowVisible, PeekMessageW, PostMessageW, RegisterWindowMessageW,
    SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, HHOOK, HOOKPROC, MSG, PM_REMOVE,
    WH_GETMESSAGE,
};
use wintheme_ipc::exclusion_rules::{
    decode_slots, is_builtin_protected_target, matches_user_exclusion_rules, ExclusionRuleSpec,
};
use wintheme_ipc::security_acl::OwnedSharedRegion;
use wintheme_ipc::shm_contract::{
    WinThemeHookMap, HOOK_MAP_MAPPING_NAME, SHELL_UNDO_WINDOW_MSG, WIN_THEME_HOOK_MAGIC,
    WIN_THEME_HOOK_VERSION,
};

#[derive(Clone)]
struct Attached32 {
    pid: u32,
    hwnd: isize,
    hhook: isize,
    exe_name: String,
    exe_path: String,
    cls: String,
}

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

fn is_handle_elevated(proc_handle: HANDLE) -> Option<bool> {
    let mut token = HANDLE::default();
    unsafe { OpenProcessToken(proc_handle, TOKEN_QUERY, &mut token) }.ok()?;
    let mut elev = TOKEN_ELEVATION::default();
    let mut out_len = 0u32;
    let ok = unsafe {
        GetTokenInformation(
            token,
            TokenElevation,
            Some((&mut elev as *mut TOKEN_ELEVATION).cast::<c_void>()),
            core::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut out_len,
        )
    }
    .is_ok();
    unsafe {
        let _ = CloseHandle(token);
    }
    ok.then_some(elev.TokenIsElevated != 0)
}

fn read_modules_best_effort(pid: u32) -> Vec<String> {
    let Ok(h) =
        (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, false, pid) })
    else {
        return Vec::new();
    };
    let mut mods = [HMODULE::default(); 64];
    let mut needed = 0u32;
    let mut out = Vec::new();
    if unsafe {
        EnumProcessModulesEx(
            h,
            mods.as_mut_ptr(),
            core::mem::size_of_val(&mods) as u32,
            &mut needed,
            LIST_MODULES_ALL,
        )
    }
    .is_ok()
    {
        let count = (needed as usize / core::mem::size_of::<HMODULE>()).min(mods.len());
        for m in &mods[..count] {
            let mut buf = [0u16; 96];
            let len = unsafe { GetModuleBaseNameW(h, *m, &mut buf) };
            if len > 0 {
                out.push(String::from_utf16_lossy(&buf[..len as usize]));
            }
        }
    }
    unsafe {
        let _ = CloseHandle(h);
    }
    out
}

fn inspect_wow64_process(pid: u32, self_elevated: bool) -> Option<(String, String, Vec<String>)> {
    let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut is_wow64 = BOOL(0);
    let ok_wow = unsafe { IsWow64Process(h, &mut is_wow64) }.is_ok() && is_wow64.as_bool();
    if !ok_wow {
        unsafe {
            let _ = CloseHandle(h);
        }
        return None;
    }

    let target_elevated = is_handle_elevated(h).unwrap_or(true);
    if target_elevated && !self_elevated {
        unsafe {
            let _ = CloseHandle(h);
        }
        return None;
    }

    let mut path_buf = [0u16; 520];
    let mut size = path_buf.len() as u32;
    let ok_path = unsafe {
        QueryFullProcessImageNameW(
            h,
            PROCESS_NAME_FORMAT(0),
            PWSTR(path_buf.as_mut_ptr()),
            &mut size,
        )
    }
    .is_ok();
    unsafe {
        let _ = CloseHandle(h);
    }
    if !ok_path || size == 0 {
        return None;
    }
    let exe_path = String::from_utf16_lossy(&path_buf[..size as usize]);
    let exe_name = Path::new(&exe_path)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string();
    if exe_name.is_empty() {
        return None;
    }
    let modules = read_modules_best_effort(pid);
    Some((exe_path, exe_name, modules))
}

fn read_class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        String::new()
    } else {
        String::from_utf16_lossy(&buf[..len as usize])
    }
}

fn load_local_stub_32() -> Option<(HMODULE, HOOKPROC)> {
    let mut buf = [0u16; 520];
    let len = unsafe { GetModuleFileNameW(None, &mut buf) } as usize;
    if len == 0 || len >= buf.len() {
        return None;
    }
    let exe_dir = Path::new(&String::from_utf16_lossy(&buf[..len])).parent()?.to_path_buf();
    let stub_path = exe_dir.join("WinThemeHookStub32.dll");
    let wide: Vec<u16> = stub_path
        .to_string_lossy()
        .encode_utf16()
        .chain(core::iter::once(0))
        .collect();
    let hmod = unsafe { LoadLibraryW(PCWSTR(wide.as_ptr())) }.ok()?;
    let func = unsafe { GetProcAddress(hmod, windows::core::s!("GetMsgProc")) }?;
    let proc: HOOKPROC = Some(unsafe { core::mem::transmute(func) });
    Some((hmod, proc))
}

fn detach_entry(item: &Attached32, undo_msg: u32) {
    let hhook = HHOOK(item.hhook as *mut c_void);
    if !hhook.is_invalid() {
        unsafe {
            let _ = UnhookWindowsHookEx(hhook);
        }
    }
    let hwnd = HWND(item.hwnd as *mut c_void);
    if undo_msg != 0 && unsafe { IsWindow(hwnd) }.as_bool() {
        unsafe {
            let _ = PostMessageW(hwnd, undo_msg, WPARAM(0), LPARAM(0));
        }
    }
}

fn reconcile_attached(
    attached: &mut HashMap<u32, Attached32>,
    active: bool,
    rules: &[ExclusionRuleSpec],
    undo_msg: u32,
) {
    let to_remove: Vec<(u32, bool)> = attached
        .iter()
        .filter_map(|(&tid, item)| {
            let hwnd = HWND(item.hwnd as *mut c_void);
            let mut pid = 0u32;
            let alive = unsafe { IsWindow(hwnd) }.as_bool()
                && unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) } != 0
                && pid == item.pid;
            if !alive {
                return Some((tid, false));
            }
            let excluded = !active
                || matches_user_exclusion_rules(rules, &item.exe_name, &item.exe_path, &item.cls);
            if excluded {
                Some((tid, true))
            } else {
                None
            }
        })
        .collect();

    for (tid, send_undo) in to_remove {
        if let Some(item) = attached.remove(&tid) {
            if send_undo {
                detach_entry(&item, undo_msg);
            } else {
                let hhook = HHOOK(item.hhook as *mut c_void);
                if !hhook.is_invalid() {
                    unsafe {
                        let _ = UnhookWindowsHookEx(hhook);
                    }
                }
            }
        }
    }
}

fn attach_new_windows(
    attached: &mut HashMap<u32, Attached32>,
    stub_mod: HMODULE,
    stub_proc: HOOKPROC,
    self_pid: u32,
    self_elevated: bool,
    rules: &[ExclusionRuleSpec],
) {
    struct Ctx<'a> {
        self_pid: u32,
        self_elevated: bool,
        stub_mod: HMODULE,
        stub_proc: HOOKPROC,
        rules: &'a [ExclusionRuleSpec],
        attached: &'a mut HashMap<u32, Attached32>,
    }

    let mut ctx = Ctx {
        self_pid,
        self_elevated,
        stub_mod,
        stub_proc,
        rules,
        attached,
    };

    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = &mut *(lparam.0 as *mut Ctx<'_>);
        if !IsWindowVisible(hwnd).as_bool() || IsHungAppWindow(hwnd).as_bool() {
            return BOOL(1);
        }
        let mut pid = 0u32;
        let tid = GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if tid == 0 || pid == 0 || pid == ctx.self_pid || ctx.attached.contains_key(&tid) {
            return BOOL(1);
        }
        let cls = read_class_name(hwnd);
        let Some((exe_path, exe_name, modules)) = inspect_wow64_process(pid, ctx.self_elevated) else {
            return BOOL(1);
        };
        if is_builtin_protected_target(&exe_name, &exe_path, &cls, &modules)
            || matches_user_exclusion_rules(ctx.rules, &exe_name, &exe_path, &cls)
        {
            return BOOL(1);
        }
        if let Ok(hhook) = SetWindowsHookExW(WH_GETMESSAGE, ctx.stub_proc, ctx.stub_mod, tid) {
            if !hhook.is_invalid() {
                let _ = PostMessageW(hwnd, 0, WPARAM(0), LPARAM(0));
                ctx.attached.insert(
                    tid,
                    Attached32 {
                        pid,
                        hwnd: hwnd.0 as isize,
                        hhook: hhook.0 as isize,
                        exe_name,
                        exe_path,
                        cls,
                    },
                );
            }
        }
        BOOL(1)
    }

    let ptr = (&mut ctx as *mut Ctx<'_>) as isize;
    let _ = unsafe { EnumWindows(Some(enum_proc), LPARAM(ptr)) };
}

fn main() {
    let parent_pid = parse_parent_pid();
    let parent_proc = if parent_pid != 0 {
        unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, parent_pid) }.ok()
    } else {
        None
    };

    let Some((stub_mod, stub_proc)) = load_local_stub_32() else {
        if let Some(h) = parent_proc {
            unsafe {
                let _ = CloseHandle(h);
            }
        }
        return;
    };

    let undo_w: Vec<u16> = SHELL_UNDO_WINDOW_MSG
        .encode_utf16()
        .chain(core::iter::once(0))
        .collect();
    let undo_msg = unsafe { RegisterWindowMessageW(PCWSTR(undo_w.as_ptr())) };
    let self_pid = std::process::id();
    let self_elevated = unsafe { is_handle_elevated(GetCurrentProcess()) }.unwrap_or(false);
    let mut attached: HashMap<u32, Attached32> = HashMap::new();
    let mut last_cfg_stamp = (0i32, 0u32, 0u32, 0u32, 0u32, 0u32, 0i32, 0i32, 0i32, 0i32);

    loop {
        let mut msg = MSG::default();
        while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
            unsafe {
                let _ = TranslateMessage(&msg);
                let _ = DispatchMessageW(&msg);
            }
        }
        if let Some(ph) = parent_proc {
            if unsafe { WaitForSingleObject(ph, 0) } == WAIT_OBJECT_0 {
                break;
            }
        }

        let shm = OwnedSharedRegion::<WinThemeHookMap>::open_readonly(HOOK_MAP_MAPPING_NAME).ok();
        let (active, rules, cfg_stamp) = match shm {
            Some(ref r) => {
                let m = r.read();
                let valid = m.magic == WIN_THEME_HOOK_MAGIC
                    && m.struct_size == core::mem::size_of::<WinThemeHookMap>() as u32
                    && m.version == WIN_THEME_HOOK_VERSION
                    && m.hook_enabled != 0;
                let stamp = (
                    m.generation,
                    m.is_dark,
                    m.dialog_theming,
                    m.rounded_corners,
                    m.refraction_strength,
                    m.accent_colorref,
                    m.workarea_top_px,
                    m.workarea_bottom_px,
                    m.workarea_left_px,
                    m.workarea_right_px,
                );
                (valid, decode_slots(&m.exclusions, m.exclusion_count), stamp)
            }
            None => (false, Vec::new(), last_cfg_stamp),
        };

        reconcile_attached(&mut attached, active, &rules, undo_msg);
        if active {
            if cfg_stamp != last_cfg_stamp {
                last_cfg_stamp = cfg_stamp;
                for item in attached.values() {
                    let hwnd = HWND(item.hwnd as *mut c_void);
                    if unsafe { IsWindow(hwnd) }.as_bool() {
                        unsafe {
                            let _ = PostMessageW(hwnd, 0, WPARAM(0), LPARAM(0));
                        }
                    }
                }
            }
            attach_new_windows(
                &mut attached,
                stub_mod,
                stub_proc,
                self_pid,
                self_elevated,
                &rules,
            );
        }
        std::thread::sleep(Duration::from_millis(250));
    }

    for item in attached.values() {
        detach_entry(item, undo_msg);
    }
    if let Some(h) = parent_proc {
        unsafe {
            let _ = CloseHandle(h);
        }
    }
}
