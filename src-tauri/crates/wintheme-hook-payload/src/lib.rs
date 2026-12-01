#![allow(non_snake_case, clippy::missing_safety_doc)]

mod chrome_classifier;
mod dialog_theme;
mod exclusion_guard;
mod titlebar_painter;

use core::ffi::c_void;
use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};

use windows::core::PCWSTR;
use windows::Win32::Foundation::{BOOL, HMODULE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::DisableThreadLibraryCalls;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetAncestor, IsWindow, RegisterWindowMessageW, GA_ROOT, HC_ACTION, MSG,
};
use wintheme_ipc::shm_contract::{WinThemeHookMap, SHELL_UNDO_WINDOW_MSG};

use chrome_classifier::{classify_window, WinThemeChromeKind};
use exclusion_guard::{is_process_excluded_at_attach, is_target_excluded_runtime, HookMapGuard};
use titlebar_painter::{apply_window_chrome, revert_window_chrome};

#[derive(Clone, Copy)]
struct TrackedWindow {
    hwnd_raw: isize,
    last_gen: i32,
    last_rev: u32,
    last_cfg_hash: u32,
    is_styled: bool,
}

static ATTACH_GEN: AtomicI32 = AtomicI32::new(0);
static UNDO_MSG: AtomicU32 = AtomicU32::new(0);

fn tracked_windows() -> &'static Mutex<Vec<TrackedWindow>> {
    static LIST: OnceLock<Mutex<Vec<TrackedWindow>>> = OnceLock::new();
    LIST.get_or_init(|| Mutex::new(Vec::new()))
}

fn compute_cfg_hash(map: &WinThemeHookMap) -> u32 {
    let mut h: u32 = 2_166_136_261;
    let fields = [
        map.is_dark,
        map.dialog_theming,
        map.rounded_corners,
        map.refraction_strength,
        map.accent_colorref,
        map.workarea_top_px as u32,
        map.workarea_bottom_px as u32,
        map.workarea_left_px as u32,
        map.workarea_right_px as u32,
    ];
    for val in fields {
        h ^= val;
        h = h.wrapping_mul(16_777_619);
    }
    h
}

fn find_or_insert_locked(list: &mut Vec<TrackedWindow>, hwnd_raw: isize) -> Option<usize> {
    if let Some(pos) = list.iter().position(|t| t.hwnd_raw == hwnd_raw) {
        return Some(pos);
    }
    if list.len() >= 64 {
        list.retain(|t| unsafe { IsWindow(HWND(t.hwnd_raw as *mut c_void)) }.as_bool());
    }
    if list.len() >= 64 {
        return None;
    }
    list.push(TrackedWindow {
        hwnd_raw,
        last_gen: -1,
        last_rev: 0,
        last_cfg_hash: 0,
        is_styled: false,
    });
    Some(list.len() - 1)
}

fn revert_all_tracked_windows() {
    let hwnds: Vec<isize> = tracked_windows()
        .lock()
        .map(|mut list| {
            let out = list
                .iter()
                .filter(|t| t.is_styled)
                .map(|t| t.hwnd_raw)
                .collect();
            list.clear();
            out
        })
        .unwrap_or_default();
    for raw in hwnds {
        revert_window_chrome(HWND(raw as *mut c_void));
    }
}

fn update_tracked_state(
    hwnd_raw: isize,
    gen: i32,
    rev: u32,
    cfg_hash: u32,
    styled: bool,
) {
    if let Ok(mut list) = tracked_windows().lock() {
        if let Some(idx) = find_or_insert_locked(&mut list, hwnd_raw) {
            list[idx].last_gen = gen;
            list[idx].last_rev = rev;
            list[idx].last_cfg_hash = cfg_hash;
            list[idx].is_styled = styled;
        }
    }
}

fn process_hook_message(msg: &MSG, map: &WinThemeHookMap) {
    if msg.hwnd.0.is_null() || !unsafe { IsWindow(msg.hwnd) }.as_bool() {
        return;
    }
    let root = unsafe { GetAncestor(msg.hwnd, GA_ROOT) };
    if root.0.is_null() || !unsafe { IsWindow(root) }.as_bool() {
        return;
    }
    let root_raw = root.0 as isize;
    let cfg_hash = compute_cfg_hash(map);
    let gen = map.generation;
    let rev = map.exclusion_revision;

    let (already_current, was_styled) = tracked_windows()
        .lock()
        .map(|mut list| {
            let Some(idx) = find_or_insert_locked(&mut list, root_raw) else {
                return (false, false);
            };
            let item = list[idx];
            (
                item.last_gen == gen && item.last_rev == rev && item.last_cfg_hash == cfg_hash,
                item.is_styled,
            )
        })
        .unwrap_or((false, false));

    if already_current {
        return;
    }

    if is_target_excluded_runtime(root, map) {
        if was_styled {
            revert_window_chrome(root);
        }
        update_tracked_state(root_raw, gen, rev, cfg_hash, false);
        return;
    }

    let kind = classify_window(root);
    let styled = if kind != WinThemeChromeKind::Ignore {
        apply_window_chrome(root, kind, map);
        true
    } else {
        if was_styled {
            revert_window_chrome(root);
        }
        false
    };
    update_tracked_state(root_raw, gen, rev, cfg_hash, styled);
}

#[no_mangle]
pub unsafe extern "system" fn WinThemeChromeGetMsgProc(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let _ = std::panic::catch_unwind(|| {
        if code != HC_ACTION as i32 || lparam.0 == 0 {
            return;
        }
        let msg = &*(lparam.0 as *const MSG);
        let shm = HookMapGuard::open_readonly();
        let undo_id = UNDO_MSG.load(Ordering::Relaxed);
        let attach_gen = ATTACH_GEN.load(Ordering::Relaxed);

        let must_revert = match shm {
            None => true,
            Some(ref guard) => {
                let map = guard.as_ref();
                (undo_id != 0 && msg.message == undo_id)
                    || map.hook_enabled == 0
                    || (attach_gen != 0 && map.generation != attach_gen)
            }
        };

        if must_revert {
            drop(shm);
            revert_all_tracked_windows();
            return;
        }
        if let Some(ref guard) = shm {
            process_hook_message(msg, guard.as_ref());
        }
    });
    CallNextHookEx(None, code, wparam, lparam)
}

#[no_mangle]
unsafe extern "system" fn DllMain(
    hmod: HMODULE,
    reason: u32,
    reserved: *mut c_void,
) -> BOOL {
    const DLL_PROCESS_ATTACH: u32 = 1;
    const DLL_PROCESS_DETACH: u32 = 0;

    if reason == DLL_PROCESS_ATTACH {
        let excluded = std::panic::catch_unwind(is_process_excluded_at_attach).unwrap_or(true);
        if excluded {
            return BOOL(0);
        }
        let wide: Vec<u16> = SHELL_UNDO_WINDOW_MSG
            .encode_utf16()
            .chain(core::iter::once(0))
            .collect();
        UNDO_MSG.store(RegisterWindowMessageW(PCWSTR(wide.as_ptr())), Ordering::Release);

        if let Some(guard) = HookMapGuard::open_readonly() {
            ATTACH_GEN.store(guard.as_ref().generation, Ordering::Release);
        }
        let _ = DisableThreadLibraryCalls(hmod);
    } else if reason == DLL_PROCESS_DETACH && reserved.is_null() {
        let _ = std::panic::catch_unwind(revert_all_tracked_windows);
    }
    BOOL(1)
}
