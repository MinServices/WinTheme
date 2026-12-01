use tauri::window::Effect;

use crate::domain::settings_models::UiSurfaceStyle;
use crate::domain::theme_models::ThemeMode;

use super::window_glass::{
    build_window_effects_config, resolve_window_glass_plan, NativeBackdropKind,
};

#[test]
fn resolves_solid_surface_without_backdrop_effects() {
    let dark_plan =
        resolve_window_glass_plan(UiSurfaceStyle::Solid, ThemeMode::Dark, 22_631, true, true, false);
    assert!(dark_plan.use_immersive_dark_mode);
    assert!(dark_plan.round_corners);
    assert_eq!(dark_plan.backdrop_kind, NativeBackdropKind::Solid);
    assert!(build_window_effects_config(dark_plan).is_none());

    let light_plan = resolve_window_glass_plan(
        UiSurfaceStyle::Solid,
        ThemeMode::Light,
        22_631,
        true,
        true,
        false,
    );
    assert!(!light_plan.use_immersive_dark_mode);
    assert!(build_window_effects_config(light_plan).is_none());
}

#[test]
fn resolves_liquid_glass_with_acrylic_and_mode_polarity() {
    let dark_plan = resolve_window_glass_plan(
        UiSurfaceStyle::LiquidGlass,
        ThemeMode::Dark,
        22_631,
        true,
        true,
        false,
    );
    assert!(dark_plan.use_immersive_dark_mode);
    assert_eq!(dark_plan.backdrop_kind, NativeBackdropKind::Acrylic);
    assert!(dark_plan.fallback_tint.is_some());

    let cfg = build_window_effects_config(dark_plan).expect("acrylic effect config");
    assert_eq!(cfg.effects, vec![Effect::Acrylic]);

    let light_plan = resolve_window_glass_plan(
        UiSurfaceStyle::LiquidGlass,
        ThemeMode::Light,
        22_631,
        true,
        true,
        false,
    );
    assert!(!light_plan.use_immersive_dark_mode);
    assert_ne!(dark_plan.fallback_tint, light_plan.fallback_tint);
}

#[test]
fn resolves_mica_backdrop_variants_by_theme_mode() {
    let dark_cfg = build_window_effects_config(resolve_window_glass_plan(
        UiSurfaceStyle::Mica,
        ThemeMode::Dark,
        22_631,
        true,
        true,
        false,
    ))
    .expect("mica dark config");
    assert_eq!(dark_cfg.effects, vec![Effect::MicaDark]);

    let light_cfg = build_window_effects_config(resolve_window_glass_plan(
        UiSurfaceStyle::Mica,
        ThemeMode::Light,
        22_631,
        true,
        true,
        false,
    ))
    .expect("mica light config");
    assert_eq!(light_cfg.effects, vec![Effect::MicaLight]);
}
