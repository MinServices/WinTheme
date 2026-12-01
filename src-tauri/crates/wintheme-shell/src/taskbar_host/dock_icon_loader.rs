use core::ffi::c_void;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, BOOL, HWND, LPARAM, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON,
    SHGFI_LARGEICON, SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, EnumChildWindows, GetClassLongPtrW, GetIconInfo, GetWindowThreadProcessId,
    SendMessageTimeoutW, GCLP_HICON, GCLP_HICONSM, HICON, ICONINFO, ICON_BIG, ICON_SMALL,
    ICON_SMALL2, SMTO_ABORTIFHUNG, WM_GETICON,
};

const ICON_EXTRACT_PX: i32 = 96;

/// Premultiplied BGRA32 icon bitmap cached in memory for smooth high-DPI dock compositing.
#[derive(Debug, Clone)]
pub struct DockIconBitmap {
    pub width: usize,
    pub height: usize,
    pub premul_bgra: Vec<u8>,
}

fn bitmap_cache() -> &'static Mutex<HashMap<String, Arc<DockIconBitmap>>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Arc<DockIconBitmap>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Loads a clean high-resolution icon for an executable or `.lnk` shortcut without ugly shortcut overlays.
pub fn resolve_cached_path_bitmap(path: &Path) -> Option<Arc<DockIconBitmap>> {
    let key = format!("path:{}", path.to_string_lossy().to_ascii_lowercase());
    if let Ok(guard) = bitmap_cache().lock() {
        if let Some(hit) = guard.get(&key) {
            return Some(Arc::clone(hit));
        }
    }
    if !path.exists() {
        return None;
    }

    let bmp = extract_shell_factory_bitmap(path)
        .or_else(|| extract_legacy_file_bitmap(path))
        .map(Arc::new)?;

    if let Ok(mut guard) = bitmap_cache().lock() {
        if guard.len() > 256 {
            guard.clear();
        }
        guard.insert(key, Arc::clone(&bmp));
    }
    Some(bmp)
}

/// Resolves the live application icon bitmap for a foreground window or Desktop (`hwnd.is_null()`).
pub fn resolve_foreground_window_icon(hwnd: HWND) -> Option<Arc<DockIconBitmap>> {
    if hwnd.0.is_null() {
        let windir = std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into());
        let explorer = std::path::PathBuf::from(windir).join("explorer.exe");
        return resolve_cached_path_bitmap(&explorer);
    }

    if let Some(exe_path) = query_hwnd_exe_path(hwnd) {
        let lower = exe_path.to_ascii_lowercase();
        if !lower.ends_with("\\applicationframehost.exe") {
            if let Some(bmp) = resolve_cached_path_bitmap(Path::new(&exe_path)) {
                return Some(bmp);
            }
        } else if let Some(uwp_bmp) = resolve_uwp_child_icon(hwnd) {
            return Some(uwp_bmp);
        }
    }

    resolve_window_hicon_bitmap(hwnd)
}

fn query_hwnd_exe_path(hwnd: HWND) -> Option<String> {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    if pid == 0 {
        return None;
    }
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut buf = [0u16; 520];
    let mut len = buf.len() as u32;
    let ok = unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
    };
    unsafe {
        let _ = CloseHandle(handle);
    }
    ok.ok()?;
    if len == 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&buf[..len as usize]))
}

fn resolve_uwp_child_icon(parent: HWND) -> Option<Arc<DockIconBitmap>> {
    struct Probe {
        parent_pid: u32,
        found: Option<Arc<DockIconBitmap>>,
        steps: usize,
    }
    let mut parent_pid = 0u32;
    unsafe { GetWindowThreadProcessId(parent, Some(&mut parent_pid)) };
    let mut state = Probe {
        parent_pid,
        found: None,
        steps: 0,
    };

    unsafe extern "system" fn on_child(child: HWND, lparam: LPARAM) -> BOOL {
        let probe = &mut *(lparam.0 as *mut Probe);
        probe.steps += 1;
        if probe.steps > 32 || probe.found.is_some() {
            return BOOL(0);
        }
        let mut child_pid = 0u32;
        GetWindowThreadProcessId(child, Some(&mut child_pid));
        if child_pid != 0 && child_pid != probe.parent_pid {
            if let Some(path) = query_hwnd_exe_path(child) {
                if let Some(bmp) = resolve_cached_path_bitmap(Path::new(&path)) {
                    probe.found = Some(bmp);
                    return BOOL(0);
                }
            }
        }
        if let Some(bmp) = resolve_window_hicon_bitmap(child) {
            probe.found = Some(bmp);
            return BOOL(0);
        }
        BOOL(1)
    }

    let _ = unsafe { EnumChildWindows(parent, Some(on_child), LPARAM((&mut state as *mut Probe) as isize)) };
    state.found
}

fn resolve_window_hicon_bitmap(hwnd: HWND) -> Option<Arc<DockIconBitmap>> {
    for kind in [ICON_BIG, ICON_SMALL2, ICON_SMALL] {
        let mut res = 0usize;
        let sent = unsafe {
            SendMessageTimeoutW(
                hwnd,
                WM_GETICON,
                WPARAM(kind as usize),
                LPARAM(0),
                SMTO_ABORTIFHUNG,
                50,
                Some(&mut res),
            )
        };
        if sent.0 != 0 && res != 0 {
            let key = format!("hwnd:{}:{kind}:{res:x}", hwnd.0 as usize);
            if let Some(bmp) = resolve_cached_hicon_bitmap(&key, HICON(res as *mut c_void)) {
                return Some(bmp);
            }
        }
    }
    for idx in [GCLP_HICON, GCLP_HICONSM] {
        let raw = unsafe { GetClassLongPtrW(hwnd, idx) };
        if raw != 0 {
            let key = format!("cls:{}:{}:{raw:x}", hwnd.0 as usize, idx.0);
            if let Some(bmp) = resolve_cached_hicon_bitmap(&key, HICON(raw as *mut c_void)) {
                return Some(bmp);
            }
        }
    }
    None
}

/// Converts a runtime `HICON` fallback (from `WM_GETICON`) into a cached premultiplied BGRA bitmap.
pub fn resolve_cached_hicon_bitmap(cache_key: &str, hicon: HICON) -> Option<Arc<DockIconBitmap>> {
    if hicon.0.is_null() {
        return None;
    }
    let key = format!("icon:{cache_key}");
    if let Ok(guard) = bitmap_cache().lock() {
        if let Some(hit) = guard.get(&key) {
            return Some(Arc::clone(hit));
        }
    }
    let bmp = hicon_to_dock_bitmap(hicon).map(Arc::new)?;
    if let Ok(mut guard) = bitmap_cache().lock() {
        if guard.len() > 256 {
            guard.clear();
        }
        guard.insert(key, Arc::clone(&bmp));
    }
    Some(bmp)
}

/// Mirrors `DeskFrame`: extracts clean PBGRA icon art via `IShellItemImageFactory::GetImage(SIIGBF_ICONONLY)`.
fn extract_shell_factory_bitmap(path: &Path) -> Option<DockIconBitmap> {
    let wide: Vec<u16> = path
        .to_string_lossy()
        .encode_utf16()
        .chain(core::iter::once(0))
        .collect();
    let factory: IShellItemImageFactory =
        unsafe { SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None) }.ok()?;
    let flags = SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK;
    let hbm = unsafe {
        factory.GetImage(
            SIZE {
                cx: ICON_EXTRACT_PX,
                cy: ICON_EXTRACT_PX,
            },
            flags,
        )
    }
    .ok()?;
    let result = hbitmap_to_dock_bitmap(hbm);
    unsafe {
        let _ = DeleteObject(hbm);
    }
    result
}

fn extract_legacy_file_bitmap(path: &Path) -> Option<DockIconBitmap> {
    let wide: Vec<u16> = path
        .to_string_lossy()
        .encode_utf16()
        .chain(core::iter::once(0))
        .collect();
    let mut info = SHFILEINFOW::default();
    let ok = unsafe {
        SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            Default::default(),
            Some(&mut info),
            core::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    if ok == 0 || info.hIcon.0.is_null() {
        return None;
    }
    let bmp = hicon_to_dock_bitmap(info.hIcon);
    unsafe {
        let _ = DestroyIcon(info.hIcon);
    }
    bmp
}

fn hicon_to_dock_bitmap(hicon: HICON) -> Option<DockIconBitmap> {
    let mut ii = ICONINFO::default();
    if unsafe { GetIconInfo(hicon, &mut ii) }.is_err() {
        return None;
    }
    let color_bmp = if !ii.hbmColor.is_invalid() {
        hbitmap_to_dock_bitmap_with_mask(ii.hbmColor, ii.hbmMask)
    } else if !ii.hbmMask.is_invalid() {
        monochrome_mask_to_dock_bitmap(ii.hbmMask)
    } else {
        None
    };
    unsafe {
        if !ii.hbmColor.is_invalid() {
            let _ = DeleteObject(ii.hbmColor);
        }
        if !ii.hbmMask.is_invalid() {
            let _ = DeleteObject(ii.hbmMask);
        }
    }
    color_bmp
}

/// Decodes monochrome 1bpp HICONs (double-height AND+XOR mask when `hbmColor` is null).
fn monochrome_mask_to_dock_bitmap(hbm_mask: HBITMAP) -> Option<DockIconBitmap> {
    let mut bm = BITMAP::default();
    let obj_bytes = unsafe {
        GetObjectW(
            hbm_mask,
            core::mem::size_of::<BITMAP>() as i32,
            Some((&mut bm as *mut BITMAP).cast::<c_void>()),
        )
    };
    if obj_bytes == 0 || bm.bmWidth <= 0 || bm.bmHeight.unsigned_abs() < 2 {
        return None;
    }
    let width = bm.bmWidth as usize;
    let total_h = bm.bmHeight.unsigned_abs() as usize;
    let height = total_h / 2;
    if width == 0 || height == 0 || width > 512 || height > 512 {
        return None;
    }

    let mem_dc = unsafe { CreateCompatibleDC(None) };
    if mem_dc.is_invalid() {
        return None;
    }
    let mut bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: core::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            biHeight: -(total_h as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut raw = vec![0u8; width * total_h * 4];
    let lines = unsafe {
        GetDIBits(
            mem_dc,
            hbm_mask,
            0,
            total_h as u32,
            Some(raw.as_mut_ptr().cast::<c_void>()),
            &mut bmi,
            DIB_RGB_COLORS,
        )
    };
    unsafe {
        let _ = DeleteDC(mem_dc);
    }
    if lines <= 0 {
        return None;
    }

    let half_bytes = width * height * 4;
    let and_plane = &raw[..half_bytes];
    let xor_plane = &raw[half_bytes..half_bytes * 2];
    let mut out = vec![0u8; half_bytes];
    for i in 0..(width * height) {
        let off = i * 4;
        let and_white = and_plane[off] != 0 || and_plane[off + 1] != 0 || and_plane[off + 2] != 0;
        let xor_white = xor_plane[off] != 0 || xor_plane[off + 1] != 0 || xor_plane[off + 2] != 0;
        match (and_white, xor_white) {
            (true, false) => {}
            (false, false) => {
                out[off + 3] = 255;
            }
            (false, true) => {
                out[off] = 255;
                out[off + 1] = 255;
                out[off + 2] = 255;
                out[off + 3] = 255;
            }
            (true, true) => {
                out[off] = 216;
                out[off + 1] = 210;
                out[off + 2] = 204;
                out[off + 3] = 220;
            }
        }
    }
    Some(DockIconBitmap {
        width,
        height,
        premul_bgra: out,
    })
}

fn hbitmap_to_dock_bitmap(hbm: HBITMAP) -> Option<DockIconBitmap> {
    hbitmap_to_dock_bitmap_with_mask(hbm, HBITMAP::default())
}

fn hbitmap_to_dock_bitmap_with_mask(hbm: HBITMAP, hbm_mask: HBITMAP) -> Option<DockIconBitmap> {
    let mut bm = BITMAP::default();
    let obj_bytes = unsafe {
        GetObjectW(
            hbm,
            core::mem::size_of::<BITMAP>() as i32,
            Some((&mut bm as *mut BITMAP).cast::<c_void>()),
        )
    };
    if obj_bytes == 0 || bm.bmWidth <= 0 || bm.bmHeight == 0 {
        return None;
    }
    let width = bm.bmWidth as usize;
    let height = bm.bmHeight.unsigned_abs() as usize;
    if width > 512 || height > 512 {
        return None;
    }

    let mem_dc = unsafe { CreateCompatibleDC(None) };
    if mem_dc.is_invalid() {
        return None;
    }

    let mut bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: core::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            biHeight: -(height as i32), // top-down BGRA
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    let mut pixels = vec![0u8; width * height * 4];
    let scan_lines = unsafe {
        GetDIBits(
            mem_dc,
            hbm,
            0,
            height as u32,
            Some(pixels.as_mut_ptr().cast::<c_void>()),
            &mut bmi,
            DIB_RGB_COLORS,
        )
    };
    let mask_pixels = if scan_lines > 0 && !hbm_mask.is_invalid() {
        let mut mp = vec![0u8; width * height * 4];
        let mut mask_bmi = bmi;
        let m_lines = unsafe {
            GetDIBits(
                mem_dc,
                hbm_mask,
                0,
                height as u32,
                Some(mp.as_mut_ptr().cast::<c_void>()),
                &mut mask_bmi,
                DIB_RGB_COLORS,
            )
        };
        if m_lines > 0 { Some(mp) } else { None }
    } else {
        None
    };

    unsafe {
        let _ = DeleteDC(mem_dc);
    }
    if scan_lines <= 0 {
        return None;
    }

    normalize_to_premultiplied_bgra(&mut pixels, mask_pixels.as_deref());
    Some(DockIconBitmap {
        width,
        height,
        premul_bgra: pixels,
    })
}

fn normalize_to_premultiplied_bgra(pixels: &mut [u8], mask_opt: Option<&[u8]>) {
    let any_alpha = pixels.chunks_exact(4).any(|p| p[3] != 0);
    if !any_alpha {
        let mut opaque_count = 0usize;
        if let Some(mask) = mask_opt {
            for (px, mk) in pixels.chunks_exact_mut(4).zip(mask.chunks_exact(4)) {
                let is_transparent = mk[0] != 0 || mk[1] != 0 || mk[2] != 0;
                px[3] = if is_transparent { 0 } else { opaque_count += 1; 255 };
                if is_transparent {
                    px[0] = 0;
                    px[1] = 0;
                    px[2] = 0;
                }
            }
        }
        if opaque_count == 0 {
            for px in pixels.chunks_exact_mut(4) {
                if px[0] != 0 || px[1] != 0 || px[2] != 0 {
                    px[3] = 255;
                }
            }
        }
        return;
    }

    // Shell image factory outputs straight BGRA (`rgb > alpha` on edges); convert safely to premultiplied.
    let straight = pixels
        .chunks_exact(4)
        .any(|p| p[0] > p[3] || p[1] > p[3] || p[2] > p[3]);
    if !straight {
        return;
    }
    for px in pixels.chunks_exact_mut(4) {
        let a = u16::from(px[3]);
        if a == 255 {
            continue;
        }
        if a == 0 {
            px[0] = 0;
            px[1] = 0;
            px[2] = 0;
            continue;
        }
        px[0] = ((u16::from(px[0]) * a + 127) / 255) as u8;
        px[1] = ((u16::from(px[1]) * a + 127) / 255) as u8;
        px[2] = ((u16::from(px[2]) * a + 127) / 255) as u8;
    }
}
