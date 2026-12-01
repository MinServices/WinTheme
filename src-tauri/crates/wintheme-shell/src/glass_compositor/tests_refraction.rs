use super::backdrop_host::should_use_live_glass_backdrop;
use super::refraction_lut::{
    eval_snell_bezel_profile, generate_refraction_displacement_bgra, generate_specular_rim_bgra,
};

#[test]
fn snell_bezel_profile_peaks_at_outer_edge_and_tapers_inward() {
    let outer = eval_snell_bezel_profile(0.01);
    let mid = eval_snell_bezel_profile(0.45);
    let inner = eval_snell_bezel_profile(1.0);
    assert!(outer > mid);
    assert!(mid >= inner);
    assert!(inner <= 0.05);
}

#[test]
fn specular_rim_highlights_edges_and_stays_transparent_in_interior() {
    let w = 64usize;
    let h = 32usize;
    let buf = generate_specular_rim_bgra(w, h, 12.0, 1.0, true, 1.0);
    assert_eq!(buf.len(), w * h * 4);

    let top_center_alpha = buf[(0 * w + (w / 2)) * 4 + 3];
    let interior_alpha = buf[((h / 2) * w + (w / 2)) * 4 + 3];
    assert!(top_center_alpha > interior_alpha);
    assert_eq!(interior_alpha, 0);
}

#[test]
fn displacement_field_outputs_neutral_center_and_positive_scale() {
    let (buf, scale) = generate_refraction_displacement_bgra(64, 40, 14.0, 1.0, 0.6);
    assert_eq!(buf.len(), 64 * 40 * 4);
    assert!(scale > 4.0);
    let center = (20 * 64 + 32) * 4;
    assert!((i16::from(buf[center + 1]) - 128).abs() <= 2);
    assert!((i16::from(buf[center + 2]) - 128).abs() <= 2);
}

#[test]
fn anti_freeze_guard_falls_back_cleanly_on_battery_or_off_transparency() {
    assert!(!should_use_live_glass_backdrop(true, true, false, true));
    assert!(!should_use_live_glass_backdrop(true, false, true, true));
    assert!(!should_use_live_glass_backdrop(false, false, false, false));
    assert!(should_use_live_glass_backdrop(true, false, false, true));
}
