use serde::{Deserialize, Serialize};

use super::settings_models::{UiPaletteId, UiSurfaceStyle};

/// Light or dark appearance polarity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    Light,
    Dark,
}

/// System-wide styling scope applied alongside a custom or Liquid Glass theme.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowsGlassPreset {
    #[default]
    Standard,
    LiquidGlassFull,
}

/// Origin category of an installed Windows `.theme` file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuiltinThemeCategory {
    System,
    EaseOfAccess,
    UserInstalled,
}

/// Desktop wallpaper fit policy corresponding to Windows Control Panel settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WallpaperFitStyle {
    Fill,
    Fit,
    Stretch,
    Tile,
    Center,
    Span,
}

impl WallpaperFitStyle {
    /// Returns `(WallpaperStyle, TileWallpaper)` registry values for Windows Desktop.
    pub fn to_registry_pair(self) -> (&'static str, &'static str) {
        match self {
            Self::Fill => ("10", "0"),
            Self::Fit => ("6", "0"),
            Self::Stretch => ("2", "0"),
            Self::Tile => ("0", "1"),
            Self::Center => ("0", "0"),
            Self::Span => ("22", "0"),
        }
    }

    /// Parses registry `(WallpaperStyle, TileWallpaper)` values into a fit enum.
    pub fn from_registry_pair(style: &str, tile: &str) -> Self {
        if tile.trim() == "1" {
            return Self::Tile;
        }
        match style.trim() {
            "6" => Self::Fit,
            "2" => Self::Stretch,
            "0" => Self::Center,
            "22" => Self::Span,
            _ => Self::Fill,
        }
    }
}

/// Parsed built-in or user-installed Windows `.theme` pack descriptor.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowsBuiltinTheme {
    pub id: String,
    pub name: String,
    pub file_path: String,
    pub category: BuiltinThemeCategory,
    pub system_mode: ThemeMode,
    pub app_mode: ThemeMode,
    pub accent_color_hex: String,
    pub wallpaper_path: String,
    pub wallpaper_style: WallpaperFitStyle,
    pub is_slideshow: bool,
    pub enable_transparency: bool,
    pub color_prevalence: bool,
    pub cursor_scheme: String,
    pub sound_scheme: String,
    pub is_active: bool,
}

/// Persisted custom theme supporting independent Day/Night wallpaper pairs.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomThemeRecord {
    pub id: String,
    pub name: String,
    pub description: String,
    pub system_mode: ThemeMode,
    pub app_mode: ThemeMode,
    pub accent_color_hex: String,
    pub enable_transparency: bool,
    pub color_prevalence: bool,
    pub day_wallpaper_path: String,
    pub night_wallpaper_path: String,
    pub wallpaper_style: WallpaperFitStyle,
    pub cursor_scheme: String,
    pub sound_scheme: String,
    pub tags: Vec<String>,
    pub exported_theme_path: String,
    #[serde(default)]
    pub glass_surface_style: Option<UiSurfaceStyle>,
    #[serde(default)]
    pub glass_frost: Option<u8>,
    #[serde(default)]
    pub ui_palette: Option<UiPaletteId>,
    #[serde(default)]
    pub windows_style_preset: WindowsGlassPreset,
    pub created_at: String,
    pub updated_at: String,
}

/// Validated payload sent from the UI to create or update a custom theme.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CustomThemeUpsertInput {
    pub id: Option<String>,
    pub name: String,
    pub description: String,
    pub system_mode: ThemeMode,
    pub app_mode: ThemeMode,
    pub accent_color_hex: String,
    pub enable_transparency: bool,
    pub color_prevalence: bool,
    pub day_wallpaper_path: String,
    pub night_wallpaper_path: String,
    pub wallpaper_style: WallpaperFitStyle,
    pub cursor_scheme: String,
    pub sound_scheme: String,
    pub tags: Vec<String>,
    #[serde(default)]
    pub glass_surface_style: Option<UiSurfaceStyle>,
    #[serde(default)]
    pub glass_frost: Option<u8>,
    #[serde(default)]
    pub ui_palette: Option<UiPaletteId>,
    #[serde(default)]
    pub windows_style_preset: WindowsGlassPreset,
}

/// Live Windows appearance and context status snapshot read from Win32 APIs.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveSystemAppearance {
    pub system_uses_light: bool,
    pub apps_use_light: bool,
    pub accent_color_hex: String,
    pub color_prevalence: bool,
    pub enable_transparency: bool,
    pub current_wallpaper: String,
    pub current_theme_path: String,
    #[serde(default)]
    pub taskbar_centered: bool,
    pub on_battery: bool,
    pub is_fullscreen_busy: bool,
}

/// Saved atomic rollback snapshot captured prior to applying a theme transition.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppearanceSnapshot {
    pub snapshot_id: String,
    pub created_at: String,
    pub reason: String,
    pub appearance: LiveSystemAppearance,
}
