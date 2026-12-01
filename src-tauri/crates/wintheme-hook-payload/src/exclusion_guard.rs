use core::ffi::c_void;
use std::path::Path;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND};
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleW};
use windows::Win32::System::Memory::{
    MapViewOfFile, OpenFileMappingW, UnmapViewOfFile, FILE_MAP_READ, MEMORY_MAPPED_VIEW_ADDRESS,
};
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::Win32::System::Threading::OpenProcessToken;
use windows::Win32::UI::WindowsAndMessaging::GetClassNameW;
use wintheme_ipc::exclusion_rules::{
    decode_slots, is_builtin_protected_target, matches_user_exclusion_rules,
};
use wintheme_ipc::shm_contract::{
    WinThemeHookMap, HOOK_MAP_MAPPING_NAME, WIN_THEME_HOOK_MAGIC, WIN_THEME_HOOK_VERSION,
};

const ANTICHEAT_DLLS: &[&str] = &[
    "easyanticheat.dll",
    "easyanticheat_x64.dll",
    "easyanticheat_x86.dll",
    "beclient.dll",
    "beclient_x64.dll",
    "vgk.dll",
    "vgc.dll",
    "faceit.dll",
    "esportal.dll",
    "xhunter1.dll",
    "mhyprot2.dll",
    "sguard64.dll",
    "anticheatexpert.dll",
    "ace-base.dll",
    "ace-ats64.dll",
    "ace-csi64.dll",
];

pub struct HookMapGuard {
    hmap: HANDLE,
    view: MEMORY_MAPPED_VIEW_ADDRESS,
}

impl HookMapGuard {
    pub unsafe fn open_readonly() -> Option<Self> {
        let name_w: Vec<u16> = HOOK_MAP_MAPPING_NAME
            .encode_utf16()
            .chain(core::iter::once(0))
            .collect();
        let hmap = OpenFileMappingW(FILE_MAP_READ.0, false, PCWSTR(name_w.as_ptr())).ok()?;
        let view = MapViewOfFile(hmap, FILE_MAP_READ, 0, 0, core::mem::size_of::<WinThemeHookMap>());
        if view.Value.is_null() {
            let _ = CloseHandle(hmap);
            return None;
        }
        let ptr = view.Value.cast::<WinThemeHookMap>();
        let map = &*ptr;
        if map.magic != WIN_THEME_HOOK_MAGIC
            || map.struct_size != core::mem::size_of::<WinThemeHookMap>() as u32
            || map.version != WIN_THEME_HOOK_VERSION
        {
            let _ = UnmapViewOfFile(view);
            let _ = CloseHandle(hmap);
            return None;
        }
        Some(Self { hmap, view })
    }

    pub unsafe fn as_ref(&self) -> &WinThemeHookMap {
        &*self.view.Value.cast::<WinThemeHookMap>()
    }
}

impl Drop for HookMapGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = UnmapViewOfFile(self.view);
            let _ = CloseHandle(self.hmap);
        }
    }
}

fn is_current_process_elevated() -> bool {
    let mut token = HANDLE::default();
    let ok = unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }.is_ok();
    if !ok {
        return true;
    }
    let mut elev = TOKEN_ELEVATION::default();
    let mut out_len = 0u32;
    let queried = unsafe {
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
    !queried || elev.TokenIsElevated != 0
}

fn current_exe_path_and_name() -> Option<(String, String)> {
    let mut buf = [0u16; 520];
    let len = unsafe { GetModuleFileNameW(None, &mut buf) } as usize;
    if len == 0 || len >= buf.len() {
        return None;
    }
    let full = String::from_utf16_lossy(&buf[..len]);
    let name = Path::new(&full)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string();
    Some((full, name))
}

fn read_window_class(hwnd: HWND) -> String {
    if hwnd.0.is_null() {
        return String::new();
    }
    let mut cls = [0u16; 160];
    let len = unsafe { GetClassNameW(hwnd, &mut cls) };
    if len <= 0 {
        String::new()
    } else {
        String::from_utf16_lossy(&cls[..len as usize])
    }
}

fn detect_loaded_anticheat_modules() -> Vec<String> {
    let mut found = Vec::new();
    for &dll in ANTICHEAT_DLLS {
        let w: Vec<u16> = dll.encode_utf16().chain(core::iter::once(0)).collect();
        if unsafe { GetModuleHandleW(PCWSTR(w.as_ptr())) }.is_ok() {
            found.push(dll.to_string());
        }
    }
    found
}

/// Safe under DllMain Loader Lock: checks elevation, Tier-1 EXEs/paths, and live SHM exclusions.
pub fn is_process_excluded_at_attach() -> bool {
    if is_current_process_elevated() {
        return true;
    }
    let Some((exe_path, exe_name)) = current_exe_path_and_name() else {
        return true;
    };
    if is_builtin_protected_target(&exe_name, &exe_path, "", &[]) {
        return true;
    }

    let guard = unsafe { HookMapGuard::open_readonly() };
    let Some(shm) = guard else {
        return true;
    };
    let map = unsafe { shm.as_ref() };
    if map.hook_enabled == 0 {
        return true;
    }
    let rules = decode_slots(&map.exclusions, map.exclusion_count);
    matches_user_exclusion_rules(&rules, &exe_name, &exe_path, "")
}

/// Invoked outside DllMain on message dispatch: checks Tier-1 classes/anti-cheat DLLs + live rules.
pub fn is_target_excluded_runtime(hwnd: HWND, map: &WinThemeHookMap) -> bool {
    let Some((exe_path, exe_name)) = current_exe_path_and_name() else {
        return true;
    };
    let cls = read_window_class(hwnd);
    let loaded_ac = detect_loaded_anticheat_modules();
    if is_builtin_protected_target(&exe_name, &exe_path, &cls, &loaded_ac) {
        return true;
    }
    let rules = decode_slots(&map.exclusions, map.exclusion_count);
    matches_user_exclusion_rules(&rules, &exe_name, &exe_path, &cls)
}
