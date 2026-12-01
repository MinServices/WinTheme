use std::sync::OnceLock;

use windows::core::{HRESULT, PCWSTR};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows::Win32::UI::WindowsAndMessaging::{EnumChildWindows, IsWindow};

type SetWindowThemeFn = unsafe extern "system" fn(HWND, PCWSTR, PCWSTR) -> HRESULT;

fn resolve_set_window_theme() -> Option<SetWindowThemeFn> {
    static FN_PTR: OnceLock<usize> = OnceLock::new();
    let raw = *FN_PTR.get_or_init(|| unsafe {
        let dll: Vec<u16> = "uxtheme.dll\0".encode_utf16().collect();
        let hmod = GetModuleHandleW(PCWSTR(dll.as_ptr()))
            .or_else(|_| LoadLibraryW(PCWSTR(dll.as_ptr())));
        match hmod {
            Ok(m) => GetProcAddress(m, windows::core::s!("SetWindowTheme"))
                .map(|p| p as usize)
                .unwrap_or(0),
            Err(_) => 0,
        }
    });
    if raw == 0 {
        None
    } else {
        Some(unsafe { core::mem::transmute::<usize, SetWindowThemeFn>(raw) })
    }
}

struct EnumThemeCtx {
    func: SetWindowThemeFn,
    theme_ptr: *const u16,
}

unsafe extern "system" fn theme_child_proc(child: HWND, lparam: LPARAM) -> BOOL {
    let ctx = &*(lparam.0 as *const EnumThemeCtx);
    let _ = (ctx.func)(child, PCWSTR(ctx.theme_ptr), PCWSTR::null());
    BOOL(1)
}

pub fn apply_dialog_tree_theme(root: HWND, enable_theme: bool, is_dark: bool) {
    if root.0.is_null() || !unsafe { IsWindow(root) }.as_bool() {
        return;
    }
    let Some(func) = resolve_set_window_theme() else {
        return;
    };
    let name = if enable_theme && is_dark {
        "DarkMode_Explorer\0"
    } else {
        "Explorer\0"
    };
    let name_w: Vec<u16> = name.encode_utf16().collect();
    unsafe {
        let _ = func(root, PCWSTR(name_w.as_ptr()), PCWSTR::null());
        let mut ctx = EnumThemeCtx {
            func,
            theme_ptr: name_w.as_ptr(),
        };
        let _ = EnumChildWindows(root, Some(theme_child_proc), LPARAM((&mut ctx as *mut EnumThemeCtx) as isize));
    }
}
