use serde::{Deserialize, Serialize};

pub const SHELL_STATE_MAPPING_NAME: &str = "Local\\WinThemeShellState";
pub const HOOK_MAP_MAPPING_NAME: &str = "Local\\WinThemeHookMap";
pub const SHELL_WAKE_EVENT_NAME: &str = "Local\\WinThemeShellWakeEvent";
pub const SHELL_UNDO_WINDOW_MSG: &str = "WinThemeChromeUndo";
pub const TASKBAR_CREATED_MSG: &str = "TaskbarCreated";

pub const WIN_THEME_SHELL_MAGIC: u32 = 0x5754_5348; // "WTSH"
pub const WIN_THEME_SHELL_VERSION: u32 = 1;
pub const WIN_THEME_HOOK_MAGIC: u32 = 0x5754_484D; // "WTHM"
pub const WIN_THEME_HOOK_VERSION: u32 = 1;
pub const MAX_EXCLUSION_SLOTS: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u32)]
pub enum ExclusionMatchCode {
    ProcessName = 1,
    ExactPath = 2,
    FolderPrefix = 3,
    WindowClass = 4,
}

impl ExclusionMatchCode {
    pub fn from_u32(val: u32) -> Option<Self> {
        match val {
            1 => Some(Self::ProcessName),
            2 => Some(Self::ExactPath),
            3 => Some(Self::FolderPrefix),
            4 => Some(Self::WindowClass),
            _ => None,
        }
    }
}

/// Fixed-layout exclusion rule entry shared across x64 & x86 binaries without pointer-sized fields.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct HookExclusionSlot {
    pub match_kind: u32,
    pub enabled: u32,
    pub pattern: [u16; 260],
}

impl Default for HookExclusionSlot {
    fn default() -> Self {
        Self {
            match_kind: 0,
            enabled: 0,
            pattern: [0u16; 260],
        }
    }
}

/// Session-local shared memory block governing the active hook stub & payload DLLs (x64 & x86 safe).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct WinThemeHookMap {
    pub magic: u32,
    pub struct_size: u32,
    pub version: u32,
    pub generation: i32,
    pub hook_enabled: u32,
    pub is_dark: u32,
    pub dialog_theming: u32,
    pub rounded_corners: u32,
    pub refraction_strength: u32,
    pub accent_colorref: u32,
    pub exclusion_revision: u32,
    pub exclusion_count: u32,
    pub workarea_top_px: i32,
    pub workarea_bottom_px: i32,
    pub workarea_left_px: i32,
    pub workarea_right_px: i32,
    pub shell_hwnd: u64,
    pub payload_path_64: [u16; 520],
    pub payload_path_32: [u16; 520],
    pub reserved: [u32; 8],
    pub exclusions: [HookExclusionSlot; MAX_EXCLUSION_SLOTS],
}

impl Default for WinThemeHookMap {
    fn default() -> Self {
        Self {
            magic: WIN_THEME_HOOK_MAGIC,
            struct_size: core::mem::size_of::<Self>() as u32,
            version: WIN_THEME_HOOK_VERSION,
            generation: 1,
            hook_enabled: 0,
            is_dark: 1,
            dialog_theming: 1,
            rounded_corners: 1,
            refraction_strength: 60,
            accent_colorref: 0x00D4_7800,
            exclusion_revision: 1,
            exclusion_count: 0,
            workarea_top_px: 0,
            workarea_bottom_px: 0,
            workarea_left_px: 0,
            workarea_right_px: 0,
            shell_hwnd: 0,
            payload_path_64: [0u16; 520],
            payload_path_32: [0u16; 520],
            reserved: [0u32; 8],
            exclusions: [HookExclusionSlot::default(); MAX_EXCLUSION_SLOTS],
        }
    }
}

/// Session-local shared memory block synchronizing `WinTheme` UI and `wintheme-shell` daemon state.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct WinThemeShellState {
    pub magic: u32,
    pub struct_size: u32,
    pub version: u32,
    pub config_seq: u32,
    pub shell_enabled: u32,
    pub top_menubar_enabled: u32,
    pub dock_position: u32,
    pub dock_icon_size: u32,
    pub dock_magnification: u32,
    pub dock_auto_hide: u32,
    pub dock_smart_hide: u32,
    pub chrome_hook_enabled: u32,
    pub dialog_theming_enabled: u32,
    pub chrome_rounded_corners: u32,
    pub game_mode_auto_pause: u32,
    pub anti_freeze_guard: u32,
    pub ui_surface_style: u32,
    pub glass_refraction_strength: u32,
    pub glass_frost: u32,
    pub is_dark: u32,
    pub accent_colorref: u32,
    pub shell_pid: u32,
    pub watchdog_pid: u32,
    pub emergency_restore_requested: u32,
    pub active_hooks_count: u32,
    pub dock_hwnd: u64,
    pub menubar_hwnd: u64,
    pub last_heartbeat_epoch_ms: i64,
    pub ui_root_dir: [u16; 260],
}

impl Default for WinThemeShellState {
    fn default() -> Self {
        Self {
            magic: WIN_THEME_SHELL_MAGIC,
            struct_size: core::mem::size_of::<Self>() as u32,
            version: WIN_THEME_SHELL_VERSION,
            config_seq: 1,
            shell_enabled: 0,
            top_menubar_enabled: 1,
            dock_position: 0,
            dock_icon_size: 48,
            dock_magnification: 0,
            dock_auto_hide: 0,
            dock_smart_hide: 1,
            chrome_hook_enabled: 0,
            dialog_theming_enabled: 1,
            chrome_rounded_corners: 1,
            game_mode_auto_pause: 1,
            anti_freeze_guard: 1,
            ui_surface_style: 0,
            glass_refraction_strength: 60,
            glass_frost: 52,
            is_dark: 1,
            accent_colorref: 0x00D4_7800,
            shell_pid: 0,
            watchdog_pid: 0,
            emergency_restore_requested: 0,
            active_hooks_count: 0,
            dock_hwnd: 0,
            menubar_hwnd: 0,
            last_heartbeat_epoch_ms: 0,
            ui_root_dir: [0u16; 260],
        }
    }
}

/// Encodes a string cleanly into a null-terminated fixed UTF-16LE buffer.
pub fn write_utf16_fixed(dest: &mut [u16], value: &str) {
    dest.fill(0);
    if dest.is_empty() || value.is_empty() {
        return;
    }
    let max_units = dest.len() - 1;
    for (idx, unit) in value.encode_utf16().take(max_units).enumerate() {
        dest[idx] = unit;
    }
}

/// Decodes a null-terminated UTF-16LE fixed buffer into a Rust `String`.
pub fn read_utf16_fixed(buf: &[u16]) -> String {
    let end = buf.iter().position(|&ch| ch == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}
