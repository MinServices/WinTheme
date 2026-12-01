use core::ffi::c_void;
use std::collections::HashMap;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{BOOL, CloseHandle, HANDLE, HMODULE, HWND, LPARAM, WPARAM};
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::ProcessStatus::{
    EnumProcessModulesEx, GetModuleBaseNameW, LIST_MODULES_ALL,
};
use windows::Win32::System::Threading::{
    IsWow64Process2, OpenProcess, OpenProcessToken, QueryFullProcessImageNameW,
    PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ,
};
use windows::Win32::System::SystemInformation::IMAGE_FILE_MACHINE_UNKNOWN;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetWindowThreadProcessId, IsHungAppWindow, IsWindow,
    IsWindowVisible, PostMessageW, RegisterWindowMessageW, SetWindowsHookExW,
    UnhookWindowsHookEx, HHOOK, HOOKPROC, WH_GETMESSAGE,
};
use wintheme_ipc::exclusion_rules::{
    decode_slots, is_builtin_protected_target, matches_user_exclusion_rules, ExclusionRuleSpec,
};
use wintheme_ipc::shm_contract::{WinThemeHookMap, SHELL_UNDO_WINDOW_MSG};

#[derive(Debug, Clone)]
pub struct AttachedThreadHook {
    pub tid: u32,
    pub pid: u32,
    pub hwnd: isize,
    pub exe_name: String,
    pub exe_path: String,
    pub window_class: String,
    pub hhook: isize,
}

/// Computes which attached threads must be detached & sent undo immediately after exclusion changes.
pub fn compute_threads_to_detach(
    attached: &[AttachedThreadHook],
    hook_enabled: bool,
    rules: &[ExclusionRuleSpec],
) -> Vec<u32> {
    if !hook_enabled {
        return attached.iter().map(|t| t.tid).collect();
    }
    attached
        .iter()
        .filter(|item| {
            matches_user_exclusion_rules(rules, &item.exe_name, &item.exe_path, &item.window_class)
        })
        .map(|item| item.tid)
        .collect()
}

pub struct WindowHookDispatcher {
    stub_64_mod: Option<HMODULE>,
    stub_64_proc: HOOKPROC,
    host32_child: Option<Child>,
    attached: HashMap<u32, AttachedThreadHook>,
    last_revision: u32,
    last_enabled: bool,
    last_cfg_stamp: (i32, u32, u32, u32, u32, u32, i32, i32, i32, i32),
    undo_msg_id: u32,
}

fn hook_cfg_stamp(map: &WinThemeHookMap) -> (i32, u32, u32, u32, u32, u32, i32, i32, i32, i32) {
    (
        map.generation,
        map.is_dark,
        map.dialog_theming,
        map.rounded_corners,
        map.refraction_strength,
        map.accent_colorref,
        map.workarea_top_px,
        map.workarea_bottom_px,
        map.workarea_left_px,
        map.workarea_right_px,
    )
}

impl WindowHookDispatcher {
    pub fn new() -> Self {
        let wide: Vec<u16> = SHELL_UNDO_WINDOW_MSG
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let undo_msg_id = unsafe { RegisterWindowMessageW(PCWSTR(wide.as_ptr())) };
        Self {
            stub_64_mod: None,
            stub_64_proc: None,
            host32_child: None,
            attached: HashMap::new(),
            last_revision: 0,
            last_enabled: false,
            last_cfg_stamp: (0, 0, 0, 0, 0, 0, 0, 0, 0, 0),
            undo_msg_id,
        }
    }

    pub fn active_count(&self) -> u32 {
        self.attached.len() as u32
    }

    pub fn reconcile_and_attach(&mut self, map: &WinThemeHookMap) {
        let enabled = map.hook_enabled != 0;
        let rules = decode_slots(&map.exclusions, map.exclusion_count);

        self.prune_dead_threads();

        if !enabled || self.last_revision != map.exclusion_revision || !self.last_enabled {
            self.last_revision = map.exclusion_revision;
            self.last_enabled = enabled;
            let snapshot: Vec<AttachedThreadHook> = self.attached.values().cloned().collect();
            let to_detach = compute_threads_to_detach(&snapshot, enabled, &rules);
            for tid in to_detach {
                self.detach_thread(tid);
            }
        }

        if !enabled {
            self.stop_host32();
            return;
        }

        let cfg_stamp = hook_cfg_stamp(map);
        if cfg_stamp != self.last_cfg_stamp {
            self.last_cfg_stamp = cfg_stamp;
            for item in self.attached.values() {
                let hwnd = HWND(item.hwnd as *mut c_void);
                if unsafe { IsWindow(hwnd) }.as_bool() {
                    // Poke attached idle windows so WH_GETMESSAGE delivers updated SHM styling immediately.
                    unsafe {
                        let _ = PostMessageW(hwnd, 0, WPARAM(0), LPARAM(0));
                    }
                }
            }
        }

        self.ensure_host32_running();
        if self.stub_64_proc.is_none() {
            self.try_load_stub_64();
        }
        let Some(hook_proc) = self.stub_64_proc else {
            return;
        };
        let Some(stub_mod) = self.stub_64_mod else {
            return;
        };

        let candidates = collect_attachable_64bit_windows(&rules, &self.attached);
        for cand in candidates {
            if self.attached.contains_key(&cand.tid) {
                continue;
            }
            if let Ok(hhook) =
                unsafe { SetWindowsHookExW(WH_GETMESSAGE, Some(hook_proc), stub_mod, cand.tid) }
            {
                if !hhook.is_invalid() {
                    let target_hwnd = HWND(cand.hwnd as *mut c_void);
                    unsafe {
                        let _ = PostMessageW(target_hwnd, 0, WPARAM(0), LPARAM(0));
                    }
                    self.attached.insert(
                        cand.tid,
                        AttachedThreadHook {
                            tid: cand.tid,
                            pid: cand.pid,
                            hwnd: cand.hwnd,
                            exe_name: cand.exe_name,
                            exe_path: cand.exe_path,
                            window_class: cand.window_class,
                            hhook: hhook.0 as isize,
                        },
                    );
                }
            }
        }
    }

    fn detach_thread(&mut self, tid: u32) {
        let Some(item) = self.attached.remove(&tid) else {
            return;
        };
        let hhook = HHOOK(item.hhook as *mut c_void);
        if !hhook.is_invalid() {
            unsafe {
                let _ = UnhookWindowsHookEx(hhook);
            }
        }
        let hwnd = HWND(item.hwnd as *mut c_void);
        if self.undo_msg_id != 0 && unsafe { IsWindow(hwnd) }.as_bool() {
            unsafe {
                let _ = PostMessageW(hwnd, self.undo_msg_id, WPARAM(0), LPARAM(0));
            }
        }
    }

    fn prune_dead_threads(&mut self) {
        let dead: Vec<u32> = self
            .attached
            .iter()
            .filter(|(_, item)| {
                let hwnd = HWND(item.hwnd as *mut c_void);
                if !unsafe { IsWindow(hwnd) }.as_bool() {
                    return true;
                }
                let mut current_pid = 0u32;
                let tid = unsafe { GetWindowThreadProcessId(hwnd, Some(&mut current_pid)) };
                tid == 0 || current_pid != item.pid
            })
            .map(|(tid, _)| *tid)
            .collect();
        for tid in dead {
            if let Some(item) = self.attached.remove(&tid) {
                let hhook = HHOOK(item.hhook as *mut c_void);
                if !hhook.is_invalid() {
                    unsafe {
                        let _ = UnhookWindowsHookEx(hhook);
                    }
                }
            }
        }
    }

    fn try_load_stub_64(&mut self) {
        let Some(stub_path) = resolve_stub_path("WinThemeHookStub64.dll") else {
            return;
        };
        let wide: Vec<u16> = stub_path
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let Ok(hmod) = (unsafe { LoadLibraryW(PCWSTR(wide.as_ptr())) }) else {
            return;
        };
        let proc = unsafe { GetProcAddress(hmod, windows::core::s!("GetMsgProc")) };
        if let Some(func) = proc {
            self.stub_64_mod = Some(hmod);
            self.stub_64_proc = Some(unsafe { core::mem::transmute(func) });
        }
    }
    fn ensure_host32_running(&mut self) {
        if let Some(child) = self.host32_child.as_mut() {
            if matches!(child.try_wait(), Ok(None)) {
                return;
            }
        }
        let Some(host_path) = resolve_stub_path("wintheme-hook-host32.exe") else {
            return;
        };
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut cmd = Command::new(host_path);
        cmd.arg("--parent-pid")
            .arg(std::process::id().to_string())
            .creation_flags(CREATE_NO_WINDOW);
        if let Ok(child) = cmd.spawn() {
            self.host32_child = Some(child);
        }
    }

    fn stop_host32(&mut self) {
        if let Some(mut child) = self.host32_child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for WindowHookDispatcher {
    fn drop(&mut self) {
        self.stop_host32();
        let tids: Vec<u32> = self.attached.keys().copied().collect();
        for tid in tids {
            self.detach_thread(tid);
        }
    }
}

struct AttachCandidate {
    tid: u32,
    pid: u32,
    hwnd: isize,
    exe_name: String,
    exe_path: String,
    window_class: String,
}

fn collect_attachable_64bit_windows(
    rules: &[ExclusionRuleSpec],
    attached: &HashMap<u32, AttachedThreadHook>,
) -> Vec<AttachCandidate> {
    struct ScanCtx<'a> {
        self_pid: u32,
        self_elevated: bool,
        rules: &'a [ExclusionRuleSpec],
        attached: &'a HashMap<u32, AttachedThreadHook>,
        out: Vec<AttachCandidate>,
    }
    let self_elevated = is_pid_elevated(std::process::id()).unwrap_or(false);
    let mut ctx = ScanCtx {
        self_pid: std::process::id(),
        self_elevated,
        rules,
        attached,
        out: Vec::new(),
    };
    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = unsafe { &mut *(lparam.0 as *mut ScanCtx<'_>) };
        if !unsafe { IsWindowVisible(hwnd) }.as_bool() || unsafe { IsHungAppWindow(hwnd) }.as_bool()
        {
            return BOOL(1);
        }
        let mut pid = 0u32;
        let tid = unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        if tid == 0 || pid == 0 || pid == ctx.self_pid || ctx.attached.contains_key(&tid) {
            return BOOL(1);
        }
        let class_name = read_class_name(hwnd);
        let Some((exe_path, is_64bit, elevated_or_blocked, modules)) =
            inspect_target_proc(pid, ctx.self_elevated)
        else {
            return BOOL(1);
        };
        if !is_64bit || elevated_or_blocked {
            return BOOL(1);
        }
        let exe_name = Path::new(&exe_path)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        if exe_name.is_empty()
            || is_builtin_protected_target(&exe_name, &exe_path, &class_name, &modules)
            || matches_user_exclusion_rules(ctx.rules, &exe_name, &exe_path, &class_name)
        {
            return BOOL(1);
        }
        ctx.out.push(AttachCandidate {
            tid,
            pid,
            hwnd: hwnd.0 as isize,
            exe_name,
            exe_path,
            window_class: class_name,
        });
        BOOL(1)
    }
    let ptr = (&mut ctx as *mut ScanCtx<'_>) as isize;
    let _ = unsafe { EnumWindows(Some(enum_proc), LPARAM(ptr)) };
    ctx.out
}

fn inspect_target_proc(
    pid: u32,
    self_elevated: bool,
) -> Option<(String, bool, bool, Vec<String>)> {
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut proc_machine = IMAGE_FILE_MACHINE_UNKNOWN;
    let mut native_machine = IMAGE_FILE_MACHINE_UNKNOWN;
    let arch_ok =
        unsafe { IsWow64Process2(handle, &mut proc_machine, Some(&mut native_machine)) }.is_ok();
    let is_64bit = arch_ok && proc_machine == IMAGE_FILE_MACHINE_UNKNOWN;

    let mut path_buf = [0u16; 520];
    let mut size = path_buf.len() as u32;
    let path = if unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            PWSTR(path_buf.as_mut_ptr()),
            &mut size,
        )
    }
    .is_ok()
    {
        String::from_utf16_lossy(&path_buf[..size as usize])
    } else {
        String::new()
    };

    let target_elevated = is_handle_elevated(handle).unwrap_or(true);
    unsafe {
        let _ = CloseHandle(handle);
    }
    let higher = target_elevated && !self_elevated;
    let modules = read_modules_best_effort(pid);
    Some((path, is_64bit, higher, modules))
}

fn is_pid_elevated(pid: u32) -> Option<bool> {
    let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let res = is_handle_elevated(h);
    unsafe {
        let _ = CloseHandle(h);
    }
    res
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

fn read_class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        String::new()
    } else {
        String::from_utf16_lossy(&buf[..len as usize]).trim().to_string()
    }
}

fn resolve_stub_path(file_name: &str) -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let direct = dir.join(file_name);
            if direct.is_file() {
                return Some(direct);
            }
            let native_sub = dir.join("native").join(file_name);
            if native_sub.is_file() {
                return Some(native_sub);
            }
        }
    }
    let manifest_native = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("resources")
        .join("native")
        .join(file_name);
    if manifest_native.is_file() {
        return Some(manifest_native);
    }
    None
}
