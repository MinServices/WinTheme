#![no_std]
#![allow(non_snake_case, clippy::missing_safety_doc)]

use core::ffi::c_void;
use core::mem::{offset_of, size_of};
use core::panic::PanicInfo;
use core::sync::atomic::{AtomicIsize, AtomicU32, Ordering};

type Bool = i32;
type Handle = *mut c_void;
type HModule = *mut c_void;
type HHook = *mut c_void;
type HookProc = unsafe extern "system" fn(i32, usize, isize) -> isize;

const TRUE: Bool = 1;
const FALSE: Bool = 0;
const DLL_PROCESS_ATTACH: u32 = 1;
const DLL_PROCESS_DETACH: u32 = 0;
const FILE_MAP_READ: u32 = 0x0004;

const WT_HOOK_MAGIC: u32 = 0x5754_484D;
const WT_HOOK_VERSION: u32 = 1;
const EXPECTED_HOOK_MAP_SIZE: usize = 69_768;

// UTF-16LE "Local\WinThemeHookMap\0"
const HOOK_MAP_NAME_W: &[u16] = &[
    b'L' as u16, b'o' as u16, b'c' as u16, b'a' as u16, b'l' as u16, b'\\' as u16, b'W' as u16,
    b'i' as u16, b'n' as u16, b'T' as u16, b'h' as u16, b'e' as u16, b'm' as u16, b'e' as u16,
    b'H' as u16, b'o' as u16, b'o' as u16, b'k' as u16, b'M' as u16, b'a' as u16, b'p' as u16, 0,
];

// ASCII "WinThemeChromeGetMsgProc\0"
const PAYLOAD_EXPORT_NAME: &[u8] = b"WinThemeChromeGetMsgProc\0";

#[repr(C)]
struct HookExclusionSlotHeader {
    match_kind: u32,
    enabled: u32,
    pattern: [u16; 260],
}

#[repr(C)]
struct WinThemeHookMapHeader {
    magic: u32,
    struct_size: u32,
    version: u32,
    generation: i32,
    hook_enabled: u32,
    is_dark: u32,
    dialog_theming: u32,
    rounded_corners: u32,
    refraction_strength: u32,
    accent_colorref: u32,
    exclusion_revision: u32,
    exclusion_count: u32,
    workarea_top_px: i32,
    workarea_bottom_px: i32,
    workarea_left_px: i32,
    workarea_right_px: i32,
    shell_hwnd: u64,
    payload_path_64: [u16; 520],
    payload_path_32: [u16; 520],
    reserved: [u32; 8],
    exclusions: [HookExclusionSlotHeader; 128],
}

const _: () = {
    assert!(size_of::<HookExclusionSlotHeader>() == 528);
    assert!(offset_of!(WinThemeHookMapHeader, generation) == 12);
    assert!(offset_of!(WinThemeHookMapHeader, shell_hwnd) == 64);
    assert!(offset_of!(WinThemeHookMapHeader, payload_path_64) == 72);
    assert!(offset_of!(WinThemeHookMapHeader, payload_path_32) == 1112);
    assert!(offset_of!(WinThemeHookMapHeader, exclusions) == 2184);
    assert!(size_of::<WinThemeHookMapHeader>() == EXPECTED_HOOK_MAP_SIZE);
};

windows_targets::link!("kernel32.dll" "system" fn OpenFileMappingW(dwdesiredaccess: u32, binherithandle: Bool, lpname: *const u16) -> Handle);
windows_targets::link!("kernel32.dll" "system" fn MapViewOfFile(hfilemappingobject: Handle, dwdesiredaccess: u32, dwfileoffsethigh: u32, dwfileoffsetlow: u32, dwnumberofbytestomap: usize) -> *const c_void);
windows_targets::link!("kernel32.dll" "system" fn UnmapViewOfFile(lpbaseaddress: *const c_void) -> Bool);
windows_targets::link!("kernel32.dll" "system" fn CloseHandle(hobject: Handle) -> Bool);
windows_targets::link!("kernel32.dll" "system" fn GetModuleFileNameW(hmodule: HModule, lpfilename: *mut u16, nsize: u32) -> u32);
windows_targets::link!("kernel32.dll" "system" fn LoadLibraryW(lplibfilename: *const u16) -> HModule);
windows_targets::link!("kernel32.dll" "system" fn FreeLibrary(hlibmodule: HModule) -> Bool);
windows_targets::link!("kernel32.dll" "system" fn GetProcAddress(hmodule: HModule, lpprocname: *const u8) -> *mut c_void);
windows_targets::link!("kernel32.dll" "system" fn DisableThreadLibraryCalls(hlibmodule: HModule) -> Bool);
windows_targets::link!("user32.dll" "system" fn CallNextHookEx(hhk: HHook, ncode: i32, wparam: usize, lparam: isize) -> isize);

static STUB_MODULE: AtomicIsize = AtomicIsize::new(0);
static PAYLOAD_LOCK: AtomicU32 = AtomicU32::new(0);
static PAYLOAD_GEN: AtomicU32 = AtomicU32::new(0);
static PAYLOAD_MOD: AtomicIsize = AtomicIsize::new(0);
static PAYLOAD_PROC: AtomicIsize = AtomicIsize::new(0);

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    loop {}
}

#[no_mangle]
pub static _fltused: i32 = 0;

#[no_mangle]
pub unsafe extern "C" fn memcpy(dest: *mut c_void, src: *const c_void, n: usize) -> *mut c_void {
    let d = dest.cast::<u8>();
    let s = src.cast::<u8>();
    let mut i = 0;
    while i < n {
        core::ptr::write_volatile(d.add(i), core::ptr::read_volatile(s.add(i)));
        i += 1;
    }
    dest
}

#[no_mangle]
pub unsafe extern "C" fn memset(s: *mut c_void, c: i32, n: usize) -> *mut c_void {
    let dst = s.cast::<u8>();
    let mut i = 0;
    while i < n {
        core::ptr::write_volatile(dst.add(i), c as u8);
        i += 1;
    }
    s
}

#[no_mangle]
pub unsafe extern "C" fn memcmp(s1: *const c_void, s2: *const c_void, n: usize) -> i32 {
    let p1 = s1.cast::<u8>();
    let p2 = s2.cast::<u8>();
    let mut i = 0;
    while i < n {
        let a = core::ptr::read_volatile(p1.add(i));
        let b = core::ptr::read_volatile(p2.add(i));
        if a != b {
            return a as i32 - b as i32;
        }
        i += 1;
    }
    0
}

fn acquire_lock() {
    while PAYLOAD_LOCK
        .compare_exchange_weak(0, 1, Ordering::Acquire, Ordering::Relaxed)
        .is_err()
    {
        core::hint::spin_loop();
    }
}

fn release_lock() {
    PAYLOAD_LOCK.store(0, Ordering::Release);
}

#[inline]
fn norm_char(ch: u16) -> u16 {
    if ch >= b'A' as u16 && ch <= b'Z' as u16 {
        ch + (b'a' - b'A') as u16
    } else if ch == b'/' as u16 {
        b'\\' as u16
    } else {
        ch
    }
}

fn bounded_len(buf: &[u16]) -> usize {
    let mut i = 0;
    while i < buf.len() && buf[i] != 0 {
        i += 1;
    }
    i
}

fn contains_dotdot(buf: &[u16], len: usize) -> bool {
    if len < 2 {
        return false;
    }
    let mut i = 0;
    while i + 1 < len {
        if buf[i] == b'.' as u16 && buf[i + 1] == b'.' as u16 {
            return true;
        }
        i += 1;
    }
    false
}

fn skip_extended_prefix(buf: &[u16], len: usize) -> &[u16] {
    if len >= 4
        && buf[0] == b'\\' as u16
        && buf[1] == b'\\' as u16
        && buf[2] == b'?' as u16
        && buf[3] == b'\\' as u16
    {
        &buf[4..len]
    } else {
        &buf[..len]
    }
}

unsafe fn validate_same_dir_payload(self_mod: HModule, candidate: &[u16; 520]) -> bool {
    if self_mod.is_null() {
        return false;
    }
    let cand_len = bounded_len(candidate);
    if cand_len == 0 || contains_dotdot(candidate, cand_len) {
        return false;
    }

    let mut self_path = [0u16; 520];
    let raw_len = GetModuleFileNameW(self_mod, self_path.as_mut_ptr(), 519) as usize;
    if raw_len == 0 || raw_len >= 519 {
        return false;
    }
    let norm_self = skip_extended_prefix(&self_path, raw_len);
    let norm_cand = skip_extended_prefix(candidate, cand_len);

    let mut dir_len = norm_self.len();
    while dir_len > 0 && norm_self[dir_len - 1] != b'\\' as u16 && norm_self[dir_len - 1] != b'/' as u16 {
        dir_len -= 1;
    }
    if dir_len == 0 || norm_cand.len() <= dir_len {
        return false;
    }

    let mut i = 0;
    while i < dir_len {
        if norm_char(norm_self[i]) != norm_char(norm_cand[i]) {
            return false;
        }
        i += 1;
    }
    let mut j = dir_len;
    while j < norm_cand.len() {
        if norm_cand[j] == b'\\' as u16 || norm_cand[j] == b'/' as u16 {
            return false;
        }
        j += 1;
    }
    true
}

unsafe fn open_hook_map() -> Option<(Handle, *const WinThemeHookMapHeader)> {
    let hmap = OpenFileMappingW(FILE_MAP_READ, FALSE, HOOK_MAP_NAME_W.as_ptr());
    if hmap.is_null() {
        return None;
    }
    let view = MapViewOfFile(hmap, FILE_MAP_READ, 0, 0, size_of::<WinThemeHookMapHeader>())
        as *const WinThemeHookMapHeader;
    if view.is_null() {
        CloseHandle(hmap);
        return None;
    }
    let hdr = &*view;
    if hdr.magic != WT_HOOK_MAGIC
        || hdr.struct_size != size_of::<WinThemeHookMapHeader>() as u32
        || hdr.version != WT_HOOK_VERSION
    {
        UnmapViewOfFile(view.cast());
        CloseHandle(hmap);
        return None;
    }
    Some((hmap, view))
}

unsafe fn close_hook_map(hmap: Handle, view: *const WinThemeHookMapHeader) {
    if !view.is_null() {
        UnmapViewOfFile(view.cast());
    }
    if !hmap.is_null() {
        CloseHandle(hmap);
    }
}

unsafe fn refresh_payload_if_needed(map: &WinThemeHookMapHeader) {
    if map.generation <= 0 || map.hook_enabled == 0 {
        return;
    }
    let target_gen = map.generation as u32;
    if PAYLOAD_GEN.load(Ordering::Acquire) == target_gen {
        return;
    }

    let self_mod = STUB_MODULE.load(Ordering::Acquire) as HModule;
    #[cfg(target_pointer_width = "64")]
    let raw_cand = &map.payload_path_64;
    #[cfg(target_pointer_width = "32")]
    let raw_cand = &map.payload_path_32;

    if !validate_same_dir_payload(self_mod, raw_cand) {
        return;
    }

    let mut local_path = [0u16; 520];
    let copy_len = bounded_len(raw_cand).min(519);
    let mut i = 0;
    while i < copy_len {
        core::ptr::write_volatile(&mut local_path[i], raw_cand[i]);
        i += 1;
    }
    core::ptr::write_volatile(&mut local_path[copy_len], 0);

    acquire_lock();
    let mut old_mod: HModule = core::ptr::null_mut();
    if PAYLOAD_GEN.load(Ordering::Relaxed) != target_gen {
        old_mod = PAYLOAD_MOD.swap(0, Ordering::SeqCst) as HModule;
        PAYLOAD_PROC.store(0, Ordering::SeqCst);
        PAYLOAD_GEN.store(target_gen, Ordering::SeqCst);

        let next_mod = LoadLibraryW(local_path.as_ptr());
        if !next_mod.is_null() {
            let proc_addr = GetProcAddress(next_mod, PAYLOAD_EXPORT_NAME.as_ptr());
            if !proc_addr.is_null() {
                PAYLOAD_MOD.store(next_mod as isize, Ordering::SeqCst);
                PAYLOAD_PROC.store(proc_addr as isize, Ordering::SeqCst);
            } else {
                FreeLibrary(next_mod);
            }
        }
    }
    release_lock();

    if !old_mod.is_null() {
        FreeLibrary(old_mod);
    }
}

#[no_mangle]
pub unsafe extern "system" fn GetMsgProc(code: i32, wparam: usize, lparam: isize) -> isize {
    if let Some((hmap, view)) = open_hook_map() {
        refresh_payload_if_needed(&*view);
        close_hook_map(hmap, view);
    }
    let raw_proc = PAYLOAD_PROC.load(Ordering::Acquire);
    if raw_proc != 0 {
        let func: HookProc = core::mem::transmute(raw_proc);
        return func(code, wparam, lparam);
    }
    CallNextHookEx(core::ptr::null_mut(), code, wparam, lparam)
}

#[cfg(target_arch = "x86_64")]
core::arch::global_asm!(
    ".globl _DllMainCRTStartup",
    "_DllMainCRTStartup:",
    "    jmp {entry}",
    entry = sym wt_dll_entry,
);

#[cfg(target_arch = "x86")]
core::arch::global_asm!(
    ".globl __DllMainCRTStartup@12",
    "__DllMainCRTStartup@12:",
    "    jmp {entry}",
    entry = sym wt_dll_entry,
);

unsafe extern "system" fn wt_dll_entry(
    hmod: HModule,
    reason: u32,
    reserved: *mut c_void,
) -> Bool {
    if reason == DLL_PROCESS_ATTACH {
        STUB_MODULE.store(hmod as isize, Ordering::Release);
        DisableThreadLibraryCalls(hmod);
    } else if reason == DLL_PROCESS_DETACH && reserved.is_null() {
        let old_mod = PAYLOAD_MOD.swap(0, Ordering::SeqCst) as HModule;
        PAYLOAD_PROC.store(0, Ordering::SeqCst);
        if !old_mod.is_null() {
            FreeLibrary(old_mod);
        }
    }
    TRUE
}
