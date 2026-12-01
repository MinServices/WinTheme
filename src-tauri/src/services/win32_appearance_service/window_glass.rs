use tauri::utils::config::WindowEffectsConfig;
use tauri::window::{Color, Effect, EffectState};
use tauri::{AppHandle, Manager, WebviewWindow};

use crate::domain::settings_models::UiSurfaceStyle;
use crate::domain::theme_models::ThemeMode;
use crate::services::app_container::AppContainer;

use super::desktop_chrome_styler::{
    is_dwm_composition_enabled, read_windows_build_number, resolve_safe_glass_strategy,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeBackdropKind {
    Solid,
    Acrylic,
    MicaDark,
    MicaLight,
}

/// Resolved DWM glass and polarity plan for a WinTheme desktop window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowGlassEffectPlan {
    pub use_immersive_dark_mode: bool,
    pub round_corners: bool,
    pub backdrop_kind: NativeBackdropKind,
    pub fallback_tint: Option<Color>,
    pub lightweight_web_blur: bool,
}

const DWMWCP_ROUND_VALUE: u32 = 2;

/// Resolves the hardware-safe DWM backdrop and polarity plan from surface settings and guard state.
pub fn resolve_window_glass_plan(
    surface: UiSurfaceStyle,
    mode: ThemeMode,
    os_build: u32,
    dwm_enabled: bool,
    anti_freeze_guard: bool,
    live_video_or_battery: bool,
) -> WindowGlassEffectPlan {
    let strategy = resolve_safe_glass_strategy(
        surface,
        os_build,
        dwm_enabled,
        anti_freeze_guard,
        live_video_or_battery,
    );
    let is_dark = matches!(mode, ThemeMode::Dark);
    match strategy.effective_surface {
        UiSurfaceStyle::Solid => WindowGlassEffectPlan {
            use_immersive_dark_mode: is_dark,
            round_corners: true,
            backdrop_kind: NativeBackdropKind::Solid,
            fallback_tint: None,
            lightweight_web_blur: strategy.lightweight_web_blur,
        },
        UiSurfaceStyle::LiquidGlass => WindowGlassEffectPlan {
            use_immersive_dark_mode: is_dark,
            round_corners: true,
            backdrop_kind: NativeBackdropKind::Acrylic,
            fallback_tint: Some(if is_dark {
                Color(15, 23, 42, 42)
            } else {
                Color(244, 248, 255, 52)
            }),
            lightweight_web_blur: strategy.lightweight_web_blur,
        },
        UiSurfaceStyle::Mica => WindowGlassEffectPlan {
            use_immersive_dark_mode: is_dark,
            round_corners: true,
            backdrop_kind: if is_dark {
                NativeBackdropKind::MicaDark
            } else {
                NativeBackdropKind::MicaLight
            },
            fallback_tint: None,
            lightweight_web_blur: strategy.lightweight_web_blur,
        },
    }
}

/// Maps `WindowGlassEffectPlan` to a Tauri `WindowEffectsConfig` (`None` clears backdrop effects).
pub fn build_window_effects_config(plan: WindowGlassEffectPlan) -> Option<WindowEffectsConfig> {
    let effect = match plan.backdrop_kind {
        NativeBackdropKind::Solid => return None,
        NativeBackdropKind::Acrylic => Effect::Acrylic,
        NativeBackdropKind::MicaDark => Effect::MicaDark,
        NativeBackdropKind::MicaLight => Effect::MicaLight,
    };

    Some(WindowEffectsConfig {
        effects: vec![effect],
        state: Some(EffectState::Active),
        radius: None,
        color: plan.fallback_tint,
        interactive: false,
    })
}

/// Applies Win11 DWM backdrop, dark-mode polarity, and rounded corners using hardware anti-freeze guards.
pub fn apply_window_glass_effect(
    window: &WebviewWindow,
    surface: UiSurfaceStyle,
    mode: ThemeMode,
    anti_freeze_guard: bool,
    live_video_or_battery: bool,
) {
    let plan = resolve_window_glass_plan(
        surface,
        mode,
        read_windows_build_number(),
        is_dwm_composition_enabled(),
        anti_freeze_guard,
        live_video_or_battery,
    );
    apply_dwm_chrome_attributes(window, plan);
    let _ = window.set_effects(build_window_effects_config(plan));
}

/// Applies glass backdrop changes to the `"main"` window managed by `AppHandle`.
pub fn sync_app_window_glass(
    app: &AppHandle,
    surface: UiSurfaceStyle,
    mode: ThemeMode,
    anti_freeze_guard: bool,
    live_video_or_battery: bool,
) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    apply_window_glass_effect(&window, surface, mode, anti_freeze_guard, live_video_or_battery);
}

/// Reads persisted surface + guard state from `AppContainer` and synchronizes the main window.
pub fn sync_window_glass_from_container(app: &AppHandle, container: &AppContainer) {
    let (surface, mode, guard_enabled, live_heavy) = container.current_window_glass_spec();
    sync_app_window_glass(app, surface, mode, guard_enabled, live_heavy);
}

#[cfg(target_os = "windows")]
fn apply_dwm_chrome_attributes(window: &WebviewWindow, plan: WindowGlassEffectPlan) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
    };

    let Ok(raw_hwnd) = window.hwnd() else {
        return;
    };
    let hwnd = HWND(raw_hwnd.0);
    let dark_flag: u32 = if plan.use_immersive_dark_mode { 1 } else { 0 };
    let corner_pref: u32 = if plan.round_corners {
        DWMWCP_ROUND_VALUE
    } else {
        0
    };

    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&dark_flag as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&corner_pref as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        );
    }
}

#[cfg(not(target_os = "windows"))]
fn apply_dwm_chrome_attributes(_window: &WebviewWindow, _plan: WindowGlassEffectPlan) {}
