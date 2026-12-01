use windows::Win32::Foundation::RECT;

use crate::glass_compositor::refraction_lut::{
    generate_refraction_displacement_bgra, generate_specular_rim_bgra, rounded_box_sdf,
};
use crate::taskbar_host::dock_icon_loader::DockIconBitmap;
use crate::taskbar_host::pinned_apps::DockAppItem;

pub const FIXED_DOCK_ICON_PX: i32 = 46;
pub const DOCK_MAG_HEADROOM_PX: i32 = 28;
const MAG_RADIUS_SLOTS: f32 = 2.8;
const MAG_MAX_SCALE: f32 = 1.48;

#[derive(Debug, Clone)]
pub struct DockIconSlot {
    pub x: i32,
    pub y: i32,
    pub size: i32,
    pub item_index: usize,
}

#[derive(Debug, Clone)]
pub struct DockGeometry {
    /// Layered foreground bounds (includes transparent headroom so magnified icons pop out).
    pub bounds: RECT,
    /// Compact glass capsule bounds (anchored without vertical stretching during hover).
    pub backdrop_bounds: RECT,
    pub corner_radius: f32,
    pub slots: Vec<DockIconSlot>,
}

/// Computes floating glass Dock capsule dimensions & WacOS-style `cos²` magnified icon slots.
pub fn compute_dock_layout(
    monitor_rect: RECT,
    position: u32,
    base_icon_size: i32,
    item_count: usize,
    hover_axis_screen: Option<f32>,
    magnify_enabled: bool,
) -> DockGeometry {
    let icon_px = base_icon_size.clamp(32, 72);
    let count = item_count.max(1);
    let gap = 14;
    let pitch = icon_px + gap;
    let edge_margin = 10;
    let pad = 12;
    let mon_w = (monitor_rect.right - monitor_rect.left).max(320);
    let mon_h = (monitor_rect.bottom - monitor_rect.top).max(240);

    let sizes = compute_wacos_icon_sizes(
        monitor_rect,
        position,
        icon_px,
        pitch,
        pad,
        item_count,
        hover_axis_screen,
        magnify_enabled,
    );

    let raw_inner: i32 = if sizes.is_empty() {
        icon_px
    } else {
        sizes.iter().sum::<i32>() + (count as i32 - 1) * gap
    };
    let max_axis_span = match position {
        1 | 2 => (mon_h - 24).max(icon_px + pad * 2),
        _ => (mon_w - 24).max(icon_px + pad * 2),
    };
    let max_inner = (max_axis_span - pad * 2).max(icon_px);
    let fit_scale = if raw_inner > max_inner && raw_inner > 0 {
        max_inner as f32 / raw_inner as f32
    } else {
        1.0
    };
    let caps_axis_span = ((raw_inner as f32 * fit_scale).round() as i32 + pad * 2).min(max_axis_span);

    let backdrop_bounds = match position {
        1 => {
            let bw = icon_px + pad * 2;
            let top = monitor_rect.top + (mon_h - caps_axis_span) / 2;
            RECT {
                left: monitor_rect.left + edge_margin,
                top,
                right: monitor_rect.left + edge_margin + bw,
                bottom: top + caps_axis_span,
            }
        }
        2 => {
            let bw = icon_px + pad * 2;
            let top = monitor_rect.top + (mon_h - caps_axis_span) / 2;
            RECT {
                left: monitor_rect.right - bw - edge_margin,
                top,
                right: monitor_rect.right - edge_margin,
                bottom: top + caps_axis_span,
            }
        }
        _ => {
            let bh = icon_px + pad * 2 + 8;
            let left = monitor_rect.left + (mon_w - caps_axis_span) / 2;
            RECT {
                left,
                top: monitor_rect.bottom - bh - edge_margin,
                right: left + caps_axis_span,
                bottom: monitor_rect.bottom - edge_margin,
            }
        }
    };

    let headroom = if magnify_enabled { DOCK_MAG_HEADROOM_PX } else { 0 };
    let bounds = match position {
        1 => RECT {
            right: backdrop_bounds.right + headroom,
            ..backdrop_bounds
        },
        2 => RECT {
            left: backdrop_bounds.left - headroom,
            ..backdrop_bounds
        },
        _ => RECT {
            top: backdrop_bounds.top - headroom,
            ..backdrop_bounds
        },
    };

    let bx = backdrop_bounds.left - bounds.left;
    let by = backdrop_bounds.top - bounds.top;
    let mut cursor = pad as f32;
    let mut slots = Vec::with_capacity(item_count);
    for (idx, &raw_sz) in sizes.iter().enumerate() {
        let sz = ((raw_sz as f32) * fit_scale).round().max(16.0) as i32;
        let boost = (sz - icon_px).max(0);
        let pos_axis = cursor.round() as i32;
        let (sx, sy) = match position {
            1 => (bx + pad, by + pos_axis),
            2 => (bx + pad - boost, by + pos_axis),
            _ => (bx + pos_axis, by + pad - boost),
        };
        slots.push(DockIconSlot {
            x: sx.max(2),
            y: sy.max(2),
            size: sz,
            item_index: idx,
        });
        cursor += (raw_sz as f32 + gap as f32) * fit_scale;
    }

    DockGeometry {
        bounds,
        backdrop_bounds,
        corner_radius: 18.0,
        slots,
    }
}

/// Evaluates WacOS `cos²` magnification sizes relative to fixed monitor-centered slot centers (`c0`).
fn compute_wacos_icon_sizes(
    monitor_rect: RECT,
    position: u32,
    icon_px: i32,
    pitch: i32,
    pad: i32,
    item_count: usize,
    hover_axis_screen: Option<f32>,
    magnify_enabled: bool,
) -> Vec<i32> {
    if item_count == 0 {
        return Vec::new();
    }
    let Some(cursor_axis) = hover_axis_screen.filter(|_| magnify_enabled) else {
        return vec![icon_px; item_count];
    };

    let mon_w = (monitor_rect.right - monitor_rect.left).max(320);
    let mon_h = (monitor_rect.bottom - monitor_rect.top).max(240);
    let gap = pitch - icon_px;
    let rest_span = (item_count as i32) * pitch - gap + pad * 2;
    let rest_start = match position {
        1 | 2 => monitor_rect.top + (mon_h - rest_span) / 2,
        _ => monitor_rect.left + (mon_w - rest_span) / 2,
    };

    let max_boost_cap = icon_px + DOCK_MAG_HEADROOM_PX - 4;
    (0..item_count)
        .map(|idx| {
            let center0 = rest_start as f32 + pad as f32 + (idx as f32) * pitch as f32 + icon_px as f32 * 0.5;
            let dist_slots = (cursor_axis - center0).abs() / (pitch as f32);
            if dist_slots >= MAG_RADIUS_SLOTS {
                return icon_px;
            }
            let k = (dist_slots / MAG_RADIUS_SLOTS * core::f32::consts::FRAC_PI_2).cos();
            let scale = 1.0 + (MAG_MAX_SCALE - 1.0) * k * k;
            ((icon_px as f32) * scale).round().clamp(icon_px as f32, max_boost_cap as f32) as i32
        })
        .collect()
}

/// Blends the specular glass rim, capsule hit-floor, and icons into a premultiplied BGRA surface.
pub fn composite_dock_chrome_pixels(
    front_bounds: RECT,
    backdrop_bounds: RECT,
    radius: f32,
    is_dark: bool,
    refraction_pct: u8,
    accent_colorref: u32,
    items: &[DockAppItem],
    slots: &[DockIconSlot],
    position: u32,
) -> Vec<u8> {
    let fw = (front_bounds.right - front_bounds.left).max(1) as usize;
    let fh = (front_bounds.bottom - front_bounds.top).max(1) as usize;
    let bx = (backdrop_bounds.left - front_bounds.left).clamp(0, fw as i32) as usize;
    let by = (backdrop_bounds.top - front_bounds.top).clamp(0, fh as i32) as usize;
    let bw = (backdrop_bounds.right - backdrop_bounds.left)
        .clamp(1, (fw - bx).max(1) as i32) as usize;
    let bh = (backdrop_bounds.bottom - backdrop_bounds.top)
        .clamp(1, (fh - by).max(1) as i32) as usize;

    let mut bgra = vec![0u8; fw * fh * 4];
    let strength = 0.65 + (f32::from(refraction_pct.min(100)) / 100.0) * 0.5;
    let mut rim = generate_specular_rim_bgra(bw, bh, radius, 1.0, is_dark, strength);
    if rim.len() == bw * bh * 4 && refraction_pct > 0 {
        let ratio = f32::from(refraction_pct.min(100)) / 100.0;
        let (disp, disp_scale) = generate_refraction_displacement_bgra(bw, bh, radius, 1.0, ratio);
        if disp.len() == rim.len() && disp_scale > 0.0 {
            apply_chromatic_rim_dispersion(&mut rim, &disp, ratio * (if is_dark { 0.14 } else { 0.18 }));
        }
    }
    if rim.len() == bw * bh * 4 {
        blit_backdrop_rim_and_hit_floor(&mut bgra, fw, bx, by, bw, bh, radius, &rim);
    }

    let backdrop_rel = RECT {
        left: bx as i32,
        top: by as i32,
        right: (bx + bw) as i32,
        bottom: (by + bh) as i32,
    };
    let r = (accent_colorref & 0xFF) as u8;
    let g = ((accent_colorref >> 8) & 0xFF) as u8;
    let b = ((accent_colorref >> 16) & 0xFF) as u8;

    let mut prev_pinned: Option<bool> = None;
    let mut prev_slot: Option<&DockIconSlot> = None;
    for slot in slots {
        let Some(item) = items.get(slot.item_index) else {
            continue;
        };
        if prev_pinned == Some(true) && !item.is_pinned {
            draw_divider_pill(&mut bgra, fw, backdrop_rel, prev_slot, slot, position);
        }
        prev_pinned = Some(item.is_pinned);
        prev_slot = Some(slot);
        if let Some(ref bmp) = item.icon_bitmap {
            blit_dock_icon_bilinear(&mut bgra, fw, fh, slot, bmp);
        }
        if !item.hwnds.is_empty() {
            let dot_r = if item.is_active { 3 } else { 2 };
            let (cx, cy) = match position {
                1 => ((backdrop_rel.left + 4).max(2), slot.y + slot.size / 2),
                2 => ((backdrop_rel.right - 5).max(backdrop_rel.left + 4), slot.y + slot.size / 2),
                _ => (slot.x + slot.size / 2, (backdrop_rel.bottom - 6).max(backdrop_rel.top + 4)),
            };
            draw_filled_dot(&mut bgra, fw, fh, cx, cy, dot_r, r, g, b, item.is_active);
        }
    }
    bgra
}

/// Copies capsule rim into the full front buffer and keeps A>=1 inside the pill for smooth hover.
fn blit_backdrop_rim_and_hit_floor(
    dst: &mut [u8],
    dst_w: usize,
    bx: usize,
    by: usize,
    bw: usize,
    bh: usize,
    radius: f32,
    rim: &[u8],
) {
    let half_w = bw as f32 * 0.5;
    let half_h = bh as f32 * 0.5;
    for y in 0..bh {
        for x in 0..bw {
            let s_off = (y * bw + x) * 4;
            let d_off = ((by + y) * dst_w + (bx + x)) * 4;
            dst[d_off] = rim[s_off];
            dst[d_off + 1] = rim[s_off + 1];
            dst[d_off + 2] = rim[s_off + 2];
            dst[d_off + 3] = rim[s_off + 3];
            if dst[d_off + 3] == 0 {
                let (sdf, _, _) = rounded_box_sdf(x as f32 + 0.5 - half_w, y as f32 + 0.5 - half_h, half_w, half_h, radius);
                if sdf < 0.5 {
                    dst[d_off + 3] = 1;
                }
            }
        }
    }
}

/// Blits a premultiplied BGRA32 icon bitmap proportionally centered with bilinear downsampling (DeskFrame style).
pub fn blit_bgra_rect_bilinear(
    dst: &mut [u8],
    dst_w: usize,
    dst_h: usize,
    box_x: i32,
    box_y: i32,
    box_size: i32,
    bmp: &DockIconBitmap,
) {
    if bmp.width == 0 || bmp.height == 0 || box_size <= 0 || dst.len() < dst_w * dst_h * 4 {
        return;
    }
    let scale = box_size as f32 / (bmp.width.max(bmp.height) as f32);
    let draw_w = ((bmp.width as f32 * scale).round() as i32).max(1);
    let draw_h = ((bmp.height as f32 * scale).round() as i32).max(1);
    let ox = box_x + (box_size - draw_w) / 2;
    let oy = box_y + (box_size - draw_h) / 2;

    for dy in 0..draw_h {
        let py = oy + dy;
        if py < 0 || py >= dst_h as i32 {
            continue;
        }
        let sy = ((dy as f32 + 0.5) * bmp.height as f32 / draw_h as f32 - 0.5)
            .clamp(0.0, (bmp.height - 1) as f32);
        let y0 = sy.floor() as usize;
        let y1 = (y0 + 1).min(bmp.height - 1);
        let fy = sy - y0 as f32;

        for dx in 0..draw_w {
            let px = ox + dx;
            if px < 0 || px >= dst_w as i32 {
                continue;
            }
            let sx = ((dx as f32 + 0.5) * bmp.width as f32 / draw_w as f32 - 0.5)
                .clamp(0.0, (bmp.width - 1) as f32);
            let x0 = sx.floor() as usize;
            let x1 = (x0 + 1).min(bmp.width - 1);
            let fx = sx - x0 as f32;

            let (sb, sg, sr, sa) = sample_bilinear_bgra(bmp, x0, x1, y0, y1, fx, fy);
            if sa <= 0.5 {
                continue;
            }
            let off = (py as usize * dst_w + px as usize) * 4;
            let inv = (255.0 - sa) / 255.0;
            dst[off] = (sb + f32::from(dst[off]) * inv).round().clamp(0.0, 255.0) as u8;
            dst[off + 1] = (sg + f32::from(dst[off + 1]) * inv).round().clamp(0.0, 255.0) as u8;
            dst[off + 2] = (sr + f32::from(dst[off + 2]) * inv).round().clamp(0.0, 255.0) as u8;
            dst[off + 3] = (sa + f32::from(dst[off + 3]) * inv).round().clamp(0.0, 255.0) as u8;
        }
    }
}

fn blit_dock_icon_bilinear(
    dst: &mut [u8],
    dst_w: usize,
    dst_h: usize,
    slot: &DockIconSlot,
    bmp: &DockIconBitmap,
) {
    blit_bgra_rect_bilinear(dst, dst_w, dst_h, slot.x, slot.y, slot.size, bmp);
}

#[inline]
fn sample_bilinear_bgra(
    bmp: &DockIconBitmap,
    x0: usize,
    x1: usize,
    y0: usize,
    y1: usize,
    fx: f32,
    fy: f32,
) -> (f32, f32, f32, f32) {
    let i00 = (y0 * bmp.width + x0) * 4;
    let i10 = (y0 * bmp.width + x1) * 4;
    let i01 = (y1 * bmp.width + x0) * 4;
    let i11 = (y1 * bmp.width + x1) * 4;
    let w00 = (1.0 - fx) * (1.0 - fy);
    let w10 = fx * (1.0 - fy);
    let w01 = (1.0 - fx) * fy;
    let w11 = fx * fy;

    let ch = |off: usize| -> f32 {
        f32::from(bmp.premul_bgra[i00 + off]) * w00
            + f32::from(bmp.premul_bgra[i10 + off]) * w10
            + f32::from(bmp.premul_bgra[i01 + off]) * w01
            + f32::from(bmp.premul_bgra[i11 + off]) * w11
    };
    (ch(0), ch(1), ch(2), ch(3))
}

fn apply_chromatic_rim_dispersion(bgra: &mut [u8], disp: &[u8], gain: f32) {
    for (px, dp) in bgra.chunks_exact_mut(4).zip(disp.chunks_exact(4)) {
        if px[3] == 0 {
            continue;
        }
        let dx = (f32::from(dp[2]) / 255.0 - 0.5).abs() * 2.0;
        let dy = (f32::from(dp[1]) / 255.0 - 0.5).abs() * 2.0;
        let edge_mag = (dx + dy).clamp(0.0, 1.0) * gain;
        let boost = (edge_mag * 255.0).round() as u8;
        px[0] = px[0].saturating_add(boost);
        px[2] = px[2].saturating_add(boost / 2);
    }
}

fn draw_divider_pill(
    bgra: &mut [u8],
    front_w: usize,
    backdrop_rel: RECT,
    prev_slot: Option<&DockIconSlot>,
    slot: &DockIconSlot,
    position: u32,
) {
    match position {
        1 | 2 => {
            let raw_y = if let Some(prev) = prev_slot {
                (prev.y + prev.size + slot.y) / 2
            } else {
                slot.y - 6
            };
            let y = raw_y.clamp(backdrop_rel.top + 4, (backdrop_rel.bottom - 5).max(backdrop_rel.top + 4));
            let x_start = backdrop_rel.left + 10;
            let x_end = (backdrop_rel.right - 10).max(x_start + 1);
            for x in x_start..x_end {
                let off = (y as usize * front_w + x as usize) * 4;
                bgra[off] = 220;
                bgra[off + 1] = 225;
                bgra[off + 2] = 235;
                bgra[off + 3] = 110;
            }
        }
        _ => {
            let raw_x = if let Some(prev) = prev_slot {
                (prev.x + prev.size + slot.x) / 2
            } else {
                slot.x - 7
            };
            let x = raw_x.clamp(backdrop_rel.left + 4, (backdrop_rel.right - 5).max(backdrop_rel.left + 4));
            let y_start = backdrop_rel.top + 12;
            let y_end = (backdrop_rel.bottom - 12).max(y_start + 1);
            for y in y_start..y_end {
                let off = (y as usize * front_w + x as usize) * 4;
                bgra[off] = 220;
                bgra[off + 1] = 225;
                bgra[off + 2] = 235;
                bgra[off + 3] = 110;
            }
        }
    }
}

fn draw_filled_dot(
    bgra: &mut [u8],
    width: usize,
    height: usize,
    cx: i32,
    cy: i32,
    radius: i32,
    r: u8,
    g: u8,
    b: u8,
    bright: bool,
) {
    let (dr, dg, db) = if bright { (r, g, b) } else { (220, 226, 238) };
    let r2 = (radius * radius) as f32;
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            let dist2 = (dx * dx + dy * dy) as f32;
            if dist2 > r2 {
                continue;
            }
            let px = cx + dx;
            let py = cy + dy;
            if px < 0 || py < 0 || px >= width as i32 || py >= height as i32 {
                continue;
            }
            let off = (py as usize * width + px as usize) * 4;
            bgra[off] = db;
            bgra[off + 1] = dg;
            bgra[off + 2] = dr;
            bgra[off + 3] = 245;
        }
    }
}
