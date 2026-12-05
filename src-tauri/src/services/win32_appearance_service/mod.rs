pub mod desktop_chrome_styler;
pub mod live_wallpaper_host;
pub mod media_server;
pub mod registry_personalize;
pub mod startup_registry;
pub mod wallpaper_controller;
pub mod wallpaper_preview;
pub mod window_glass;

#[cfg(test)]
mod tests_desktop_chrome_styler;
#[cfg(test)]
mod tests_win32_personalize;
#[cfg(test)]
mod tests_window_glass;

pub use desktop_chrome_styler::{
    hex_to_colorref_bgr, is_dwm_composition_enabled, read_windows_build_number,
    resolve_safe_glass_strategy, sync_desktop_windows_chrome, SafeGlassDecision,
};

pub use live_wallpaper_host::{
    apply_live_wallpaper_on_desktop, run_live_wallpaper_worker_mode, stop_live_wallpaper_on_desktop,
};
pub use media_server::LocalMediaServer;
pub use registry_personalize::{
    abgr_dword_to_hex, build_accent_palette_bytes, extract_start_color_menu_abgr,
    hex_to_abgr_dword, hex_to_argb_dword, parse_hex_rgb, read_cursor_schemes,
    read_live_appearance_from_registry, read_sound_schemes, write_personalize_and_accent,
    PersonalizeWriteSpec,
};
pub use startup_registry::{
    build_startup_command_value, read_windows_startup_enabled, reconcile_windows_startup,
    sync_windows_startup_registry,
};
pub use wallpaper_controller::{
    apply_wallpaper_and_broadcast, apply_wallpaper_only, broadcast_theme_change,
    launch_native_theme_file, pick_file_with_dialog, read_current_wallpaper_path, DialogFilterKind,
};
pub use wallpaper_preview::{
    classify_wallpaper_media, is_live_desktop_media, load_wallpaper_preview_data_url,
    WallpaperMediaKind,
};
pub use window_glass::{
    apply_window_glass_effect, build_window_effects_config, resolve_window_glass_plan,
    sync_app_window_glass, sync_window_glass_from_container, NativeBackdropKind,
    WindowGlassEffectPlan,
};
