use core::ffi::c_void;
use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

use windows::core::PCWSTR;
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, HBITMAP,
};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK, SIIGBF_RESIZETOFIT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    SystemParametersInfoW, SPI_GETDESKWALLPAPER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
};

const THUMB_W: i32 = 64;
const THUMB_H: i32 = 36;
const TOP_SAMPLE_ROWS: usize = 4;
const PROBE_INTERVAL_MS: u64 = 4_000;
const DARK_HYSTERESIS_LOW: f32 = 0.45;
const LIGHT_HYSTERESIS_HIGH: f32 = 0.62;

/// Cached wallpaper top-strip luminance sampler to keep TopMenuBar text readable over any backdrop.
pub struct WallpaperContrastMonitor {
    last_probe_ms: u64,
    has_probed: bool,
    cached_key: String,
    cached_top_luma: Option<f32>,
    last_light_ink: bool,
}

impl Default for WallpaperContrastMonitor {
    fn default() -> Self {
        Self {
            last_probe_ms: 0,
            has_probed: false,
            cached_key: String::new(),
            cached_top_luma: None,
            // Default to smoked glass + light ink until a genuinely bright wallpaper is verified.
            last_light_ink: true,
        }
    }
}

impl WallpaperContrastMonitor {
    /// Returns `true` when TopMenuBar should render smoked glass + crisp light ink,
    /// or `false` when Light Mode sits over a verified bright wallpaper with strong white frost.
    pub fn resolve(&mut self, system_is_dark: bool, now_ms: u64, force: bool) -> bool {
        if system_is_dark {
            self.last_light_ink = true;
            return true;
        }
        let due = !self.has_probed
            || force
            || now_ms.saturating_sub(self.last_probe_ms) >= PROBE_INTERVAL_MS;
        if due {
            self.has_probed = true;
            self.last_probe_ms = now_ms;
            self.refresh_wallpaper_luma();
        }
        let next = resolve_bar_use_light_ink(
            system_is_dark,
            self.cached_top_luma,
            self.last_light_ink,
        );
        self.last_light_ink = next;
        next
    }

    fn refresh_wallpaper_luma(&mut self) {
        if let Some(path) = read_current_wallpaper_path() {
            let meta = fs::metadata(&path).ok();
            let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
            let mtime = meta
                .as_ref()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let key = format!("file:{}:{}:{}", path, size, mtime);
            if key == self.cached_key {
                return;
            }
            if let Some(luma) = sample_image_top_strip_luma(Path::new(&path)) {
                self.cached_key = key;
                self.cached_top_luma = Some(luma);
                return;
            }
        }

        if let Some(rgb_str) = read_hkcu_string("Control Panel\\Colors", "Background") {
            let key = format!("color:{}", rgb_str);
            if key == self.cached_key {
                return;
            }
            self.cached_key = key;
            self.cached_top_luma = parse_color_rgb_string(&rgb_str);
            return;
        }

        self.cached_key.clear();
        self.cached_top_luma = None;
    }
}

/// Decides TopMenuBar ink polarity from Windows theme + top-strip wallpaper luminance.
pub fn resolve_bar_use_light_ink(
    system_is_dark: bool,
    wallpaper_top_luma: Option<f32>,
    prev_light_ink: bool,
) -> bool {
    if system_is_dark {
        return true;
    }
    let Some(luma) = wallpaper_top_luma else {
        return false;
    };
    if luma < DARK_HYSTERESIS_LOW {
        return true;
    }
    if luma >= LIGHT_HYSTERESIS_HIGH {
        return false;
    }
    prev_light_ink
}

/// Computes average Rec.709 luminance (`0.0..=1.0`) from a top-down 32bpp BGRA pixel slice.
pub fn compute_bgra_luma(bgra: &[u8]) -> f32 {
    let mut sum = 0.0f64;
    let mut count = 0usize;
    for px in bgra.chunks_exact(4) {
        let b = f64::from(px[0]) / 255.0;
        let g = f64::from(px[1]) / 255.0;
        let r = f64::from(px[2]) / 255.0;
        sum += 0.2126 * r + 0.7152 * g + 0.0722 * b;
        count += 1;
    }
    if count == 0 {
        return 0.5;
    }
    (sum / count as f64).clamp(0.0, 1.0) as f32
}

/// Parses `"R G B"` (as stored in `HKCU\Control Panel\Colors\Background`) into Rec.709 luminance.
pub fn parse_color_rgb_string(s: &str) -> Option<f32> {
    let mut parts = s.split_whitespace();
    let r = parts.next()?.parse::<u8>().ok()?;
    let g = parts.next()?.parse::<u8>().ok()?;
    let b = parts.next()?.parse::<u8>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    let luma = (0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b)) / 255.0;
    Some(luma.clamp(0.0, 1.0))
}

fn read_current_wallpaper_path() -> Option<String> {
    let mut wide = [0u16; 520];
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            wide.len() as u32,
            Some(wide.as_mut_ptr().cast::<c_void>()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    if ok.is_ok() {
        let end = wide.iter().position(|&c| c == 0).unwrap_or(wide.len());
        let path = String::from_utf16_lossy(&wide[..end]).trim().to_string();
        if !path.is_empty() && Path::new(&path).exists() {
            return Some(path);
        }
    }
    let reg_path = read_hkcu_string("Control Panel\\Desktop", "WallPaper")?;
    (!reg_path.is_empty() && Path::new(&reg_path).exists()).then_some(reg_path)
}

fn read_hkcu_string(subkey: &str, value: &str) -> Option<String> {
    let wide_key: Vec<u16> = subkey.encode_utf16().chain(core::iter::once(0)).collect();
    let wide_val: Vec<u16> = value.encode_utf16().chain(core::iter::once(0)).collect();
    let mut buf = [0u16; 520];
    let mut cb = (buf.len() * 2) as u32;
    let err = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(wide_key.as_ptr()),
            PCWSTR(wide_val.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast::<c_void>()),
            Some(&mut cb),
        )
    };
    if err.0 != 0 {
        return None;
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let text = String::from_utf16_lossy(&buf[..end]).trim().to_string();
    (!text.is_empty()).then_some(text)
}

fn sample_image_top_strip_luma(path: &Path) -> Option<f32> {
    let wide: Vec<u16> = path
        .to_string_lossy()
        .encode_utf16()
        .chain(core::iter::once(0))
        .collect();
    let factory: IShellItemImageFactory =
        unsafe { SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None) }.ok()?;
    let hbm: HBITMAP = unsafe {
        factory.GetImage(
            SIZE {
                cx: THUMB_W,
                cy: THUMB_H,
            },
            SIIGBF_RESIZETOFIT | SIIGBF_BIGGERSIZEOK,
        )
    }
    .ok()?;

    let luma = read_top_strip_from_hbitmap(hbm);
    unsafe {
        let _ = DeleteObject(hbm);
    }
    luma
}

fn read_top_strip_from_hbitmap(hbm: HBITMAP) -> Option<f32> {
    let mem_dc = unsafe { CreateCompatibleDC(None) };
    if mem_dc.is_invalid() {
        return None;
    }
    let mut bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: core::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: THUMB_W,
            biHeight: -THUMB_H, // top-down scanlines so row 0..TOP_SAMPLE_ROWS matches screen top
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = vec![0u8; (THUMB_W * THUMB_H * 4) as usize];
    let lines = unsafe {
        GetDIBits(
            mem_dc,
            hbm,
            0,
            THUMB_H as u32,
            Some(pixels.as_mut_ptr().cast::<c_void>()),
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
    let row_bytes = (THUMB_W as usize) * 4;
    let sample_bytes = (row_bytes * TOP_SAMPLE_ROWS).min(pixels.len());
    Some(compute_bgra_luma(&pixels[..sample_bytes]))
}
