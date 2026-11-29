use std::path::Path;

use crate::domain::WinThemeError;
use crate::services::system_theme_service::{expand_windows_env_vars, validate_safe_file_path};

const MAX_PREVIEW_BYTES: u64 = 16 * 1024 * 1024;
const BASE64_TABLE: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Media category supported for WinTheme previews and desktop wallpapers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WallpaperMediaKind {
    StaticImage,
    AnimatedImage,
    Video,
}

/// Classifies a file extension into media category and MIME content type.
pub fn classify_wallpaper_media(path: &Path) -> Option<(WallpaperMediaKind, &'static str)> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "jpg" | "jpeg" => Some((WallpaperMediaKind::StaticImage, "image/jpeg")),
        "png" => Some((WallpaperMediaKind::StaticImage, "image/png")),
        "bmp" => Some((WallpaperMediaKind::StaticImage, "image/bmp")),
        "webp" => Some((WallpaperMediaKind::AnimatedImage, "image/webp")),
        "gif" => Some((WallpaperMediaKind::AnimatedImage, "image/gif")),
        "mp4" => Some((WallpaperMediaKind::Video, "video/mp4")),
        "webm" => Some((WallpaperMediaKind::Video, "video/webm")),
        "mov" => Some((WallpaperMediaKind::Video, "video/quicktime")),
        "mkv" => Some((WallpaperMediaKind::Video, "video/x-matroska")),
        _ => None,
    }
}

/// Returns `true` when the path requires the WebView live desktop layer (GIF or video).
pub fn is_live_desktop_media(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "gif" | "mp4" | "webm" | "mov" | "mkv"
    )
}

/// Reads a local image safely and returns a `data:image/...;base64,...` URI for WebView display.
pub fn load_wallpaper_preview_data_url(raw_path: &str) -> Result<Option<String>, WinThemeError> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }

    let expanded = expand_windows_env_vars(trimmed);
    if expanded.is_empty() {
        return Ok(None);
    }

    let safe_path = validate_safe_file_path(Path::new(&expanded))?;
    let Some((kind, mime)) = classify_wallpaper_media(&safe_path) else {
        return Ok(None);
    };
    if matches!(kind, WallpaperMediaKind::Video) || !safe_path.is_file() {
        return Ok(None);
    }

    let meta = std::fs::metadata(&safe_path)?;
    if meta.len() == 0 || meta.len() > MAX_PREVIEW_BYTES {
        return Ok(None);
    }

    let bytes = std::fs::read(&safe_path)?;
    let encoded = encode_base64_standard(&bytes);
    Ok(Some(format!("data:{mime};base64,{encoded}")))
}

/// Encodes raw bytes using standard RFC 4648 Base64 alphabet.
pub fn encode_base64_standard(input: &[u8]) -> String {
    if input.is_empty() {
        return String::new();
    }
    let out_len = input.len().div_ceil(3) * 4;
    let mut out = String::with_capacity(out_len);

    for chunk in input.chunks(3) {
        let b0 = chunk[0] as usize;
        let b1 = chunk.get(1).copied().unwrap_or(0) as usize;
        let b2 = chunk.get(2).copied().unwrap_or(0) as usize;
        let combined = (b0 << 16) | (b1 << 8) | b2;

        out.push(BASE64_TABLE[(combined >> 18) & 0x3F] as char);
        out.push(BASE64_TABLE[(combined >> 12) & 0x3F] as char);

        if chunk.len() > 1 {
            out.push(BASE64_TABLE[(combined >> 6) & 0x3F] as char);
        } else {
            out.push('=');
        }

        if chunk.len() > 2 {
            out.push(BASE64_TABLE[combined & 0x3F] as char);
        } else {
            out.push('=');
        }
    }

    out
}
