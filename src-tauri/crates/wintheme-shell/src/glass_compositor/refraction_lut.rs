use std::sync::OnceLock;

const LUT_SAMPLES: usize = 257;

fn snell_lut() -> &'static [f32; LUT_SAMPLES] {
    static LUT: OnceLock<[f32; LUT_SAMPLES]> = OnceLock::new();
    LUT.get_or_init(|| {
        const REFRACTIVE_INDEX: f32 = 1.5;
        const SLOPE_SCALE: f32 = 2.5;
        let mut table = [0.0f32; LUT_SAMPLES];
        let mut max_disp = 0.0f32;

        for (i, slot) in table.iter_mut().enumerate() {
            let t = (i as f32 / (LUT_SAMPLES - 1) as f32).max(1e-4);
            let u = 1.0 - t;
            let denom = (1.0 - u.powi(4)).max(1e-6).powf(0.75);
            let slope = (u.powi(3) / denom) * SLOPE_SCALE;
            let theta_in = slope.atan();
            let sin_out = (theta_in.sin() / REFRACTIVE_INDEX).clamp(-1.0, 1.0);
            let theta_out = sin_out.asin();
            let disp = (theta_in - theta_out).tan().max(0.0);
            *slot = disp;
            if disp > max_disp {
                max_disp = disp;
            }
        }
        if max_disp > 0.0 {
            for val in &mut table {
                *val /= max_disp;
            }
        }
        table
    })
}

/// Evaluates normalized Snell refraction magnitude at normalized bezel depth `t in [0, 1]`.
pub fn eval_snell_bezel_profile(t: f32) -> f32 {
    let lut = snell_lut();
    let clamped = t.clamp(0.0, 1.0) * (LUT_SAMPLES - 1) as f32;
    let idx = (clamped as usize).min(LUT_SAMPLES - 2);
    let frac = clamped - idx as f32;
    lut[idx] + (lut[idx + 1] - lut[idx]) * frac
}

/// Signed distance & outward unit normal `(sdf, nx, ny)` for a centered rounded box.
pub fn rounded_box_sdf(px: f32, py: f32, half_w: f32, half_h: f32, radius: f32) -> (f32, f32, f32) {
    let r = radius.min(half_w).min(half_h).max(0.0);
    let qx = px.abs() - (half_w - r);
    let qy = py.abs() - (half_h - r);

    let (sdf, mut nx, mut ny) = if qx > 0.0 && qy > 0.0 {
        let len = (qx * qx + qy * qy).sqrt();
        if len > 1e-5 {
            (len - r, qx / len, qy / len)
        } else {
            (-r, core::f32::consts::FRAC_1_SQRT_2, core::f32::consts::FRAC_1_SQRT_2)
        }
    } else if qx > qy {
        (qx - r, 1.0, 0.0)
    } else {
        (qy - r, 0.0, 1.0)
    };

    if px < 0.0 {
        nx = -nx;
    }
    if py < 0.0 {
        ny = -ny;
    }
    (sdf, nx, ny)
}

/// Generates a premultiplied BGRA8 specular rim highlight texture emphasizing top & bottom glass curves.
pub fn generate_specular_rim_bgra(
    width: usize,
    height: usize,
    radius: f32,
    dpi_scale: f32,
    is_dark: bool,
    strength: f32,
) -> Vec<u8> {
    if width == 0 || height == 0 {
        return Vec::new();
    }
    let scale = dpi_scale.max(1.0);
    let half_w = width as f32 * 0.5;
    let half_h = height as f32 * 0.5;
    let band = (width.min(height) as f32 * 0.08).clamp(2.0 * scale, 6.0 * scale);
    let gain = if is_dark { 0.80 } else { 0.88 } * strength.clamp(0.0, 1.5);

    let mut out = vec![0u8; width * height * 4];
    for y in 0..height {
        for x in 0..width {
            let px = x as f32 + 0.5 - half_w;
            let py = y as f32 + 0.5 - half_h;
            let (sdf, _nx, ny) = rounded_box_sdf(px, py, half_w, half_h, radius);
            let coverage = (0.5 - sdf).clamp(0.0, 1.0);
            if coverage <= 0.0 {
                continue;
            }
            let dist_inside = (-sdf).max(0.0);
            if dist_inside > band {
                continue;
            }
            let soft = (1.0 - dist_inside / band).powi(3);
            let edge = 0.82 * (-dist_inside / (0.55 * scale)).exp() + 0.16 * soft;
            // Emphasize upper edge & gentle bottom bounce while tapering vertical sides.
            let top_dot = (-ny).max(0.0).powi(2);
            let bottom_dot = ny.max(0.0).powi(2);
            let angular = 0.05 + 0.85 * top_dot + 0.95 * bottom_dot;
            let alpha = (coverage * edge * angular * gain).clamp(0.0, 1.0);
            let byte = (alpha * 255.0).round() as u8;
            let off = (y * width + x) * 4;
            out[off] = byte;
            out[off + 1] = byte;
            out[off + 2] = byte;
            out[off + 3] = byte;
        }
    }
    out
}

/// Generates an RG displacement vector field for bezel refraction along the rounded border.
pub fn generate_refraction_displacement_bgra(
    width: usize,
    height: usize,
    radius: f32,
    dpi_scale: f32,
    refraction_ratio: f32,
) -> (Vec<u8>, f32) {
    if width == 0 || height == 0 {
        return (Vec::new(), 2.0);
    }
    let scale = dpi_scale.max(1.0);
    let min_side = width.min(height) as f32;
    let bezel = (min_side * 0.25).clamp(4.0 * scale, 20.0 * scale);
    let dmax = (min_side * 0.8).min(60.0 * scale) * (0.4 + 0.8 * refraction_ratio.clamp(0.0, 1.0));
    let disp_scale = 2.0 * dmax + 2.0;

    let half_w = width as f32 * 0.5;
    let half_h = height as f32 * 0.5;
    let mut out = vec![0u8; width * height * 4];

    for y in 0..height {
        for x in 0..width {
            let px = x as f32 + 0.5 - half_w;
            let py = y as f32 + 0.5 - half_h;
            let (sdf, nx, ny) = rounded_box_sdf(px, py, half_w, half_h, radius);
            let t = (-sdf / bezel).clamp(0.0, 1.0);
            let mag = dmax * eval_snell_bezel_profile(t);
            let dx = -nx * mag;
            let dy = -ny * mag;

            let b = ((0.5 + dx / disp_scale) * 255.0).round().clamp(0.0, 255.0) as u8;
            let g = ((0.5 + dy / disp_scale) * 255.0).round().clamp(0.0, 255.0) as u8;
            let off = (y * width + x) * 4;
            out[off] = 128; // B channel unused
            out[off + 1] = g;
            out[off + 2] = b; // R channel
            out[off + 3] = 255;
        }
    }
    (out, disp_scale)
}
