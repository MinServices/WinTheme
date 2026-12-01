use crate::domain::settings_models::UiSurfaceStyle;

use super::desktop_chrome_styler::{hex_to_colorref_bgr, resolve_safe_glass_strategy};

#[test]
fn prevents_legacy_acrylic_drag_freeze_on_older_builds_when_guard_enabled() {
    let win10 = resolve_safe_glass_strategy(UiSurfaceStyle::LiquidGlass, 19045, true, true, false);
    assert_eq!(win10.effective_surface, UiSurfaceStyle::Solid);
    assert!(win10.lightweight_web_blur);

    let win11_21h2 =
        resolve_safe_glass_strategy(UiSurfaceStyle::LiquidGlass, 22000, true, true, false);
    assert_eq!(win11_21h2.effective_surface, UiSurfaceStyle::Mica);
    assert!(win11_21h2.lightweight_web_blur);

    let win11_23h2 =
        resolve_safe_glass_strategy(UiSurfaceStyle::LiquidGlass, 22631, true, true, false);
    assert_eq!(win11_23h2.effective_surface, UiSurfaceStyle::LiquidGlass);
    assert!(!win11_23h2.lightweight_web_blur);
}

#[test]
fn disables_dwm_backdrop_and_enables_lite_blur_when_dwm_composition_disabled() {
    let no_dwm =
        resolve_safe_glass_strategy(UiSurfaceStyle::LiquidGlass, 22631, false, true, false);
    assert_eq!(no_dwm.effective_surface, UiSurfaceStyle::Solid);
    assert!(no_dwm.lightweight_web_blur);
}

#[test]
fn enables_lightweight_web_blur_for_live_video_or_battery_without_dropping_23h2_glass() {
    let guarded =
        resolve_safe_glass_strategy(UiSurfaceStyle::LiquidGlass, 22631, true, true, true);
    assert_eq!(guarded.effective_surface, UiSurfaceStyle::LiquidGlass);
    assert!(guarded.lightweight_web_blur);

    let unguarded =
        resolve_safe_glass_strategy(UiSurfaceStyle::LiquidGlass, 22631, true, false, true);
    assert!(!unguarded.lightweight_web_blur);
}

#[test]
fn converts_hex_accent_into_win32_colorref_bgr_order() {
    assert_eq!(hex_to_colorref_bgr("#38BDF8").expect("hex"), 0x00F8_BD38);
    assert_eq!(hex_to_colorref_bgr("#10B981").expect("hex"), 0x0081_B910);
}
