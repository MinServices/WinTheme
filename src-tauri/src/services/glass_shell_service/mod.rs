pub mod exclusion_sync;
pub mod running_apps;
pub mod watchdog;

#[cfg(test)]
mod tests_glass_shell;

use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::{Arc, Mutex};

use wintheme_ipc::emergency_restore::{
    broadcast_chrome_undo_nonblocking, perform_emergency_shell_restore,
    perform_taskbar_and_workarea_restore_only,
};
use wintheme_ipc::security_acl::{signal_shell_wake_event, OwnedSharedRegion};
use wintheme_ipc::shm_contract::{
    write_utf16_fixed, WinThemeHookMap, WinThemeShellState, HOOK_MAP_MAPPING_NAME,
    SHELL_STATE_MAPPING_NAME,
};

use crate::domain::settings_models::{AppSettings, UiSurfaceStyle};
use crate::domain::shell_models::{
    DockPosition, HookExclusionRule, ShellRuntimeStatus, ShellSettings,
};
use crate::domain::theme_models::ThemeMode;
use crate::services::win32_appearance_service::parse_hex_rgb;

use exclusion_sync::{pack_exclusion_slots, write_excluded_windows_txt};

#[derive(Debug, Clone)]
pub struct ResolvedNativeAssets {
    pub shell_exe: Option<PathBuf>,
    pub hook_stub_64: Option<PathBuf>,
    pub hook_stub_32: Option<PathBuf>,
    pub chrome_payload_64: Option<PathBuf>,
    pub chrome_payload_32: Option<PathBuf>,
}

impl ResolvedNativeAssets {
    pub fn shell_ready(&self) -> bool {
        self.shell_exe.as_ref().is_some_and(|p| p.exists())
    }

    pub fn hook_dlls_ready(&self) -> bool {
        self.hook_stub_64.as_ref().is_some_and(|p| p.exists())
            && self.chrome_payload_64.as_ref().is_some_and(|p| p.exists())
    }
}

struct CoordinatorInner {
    root_dir: PathBuf,
    shell_shm: Option<OwnedSharedRegion<WinThemeShellState>>,
    hook_shm: Option<OwnedSharedRegion<WinThemeHookMap>>,
    shell_child: Option<Child>,
    watchdog_child: Option<Child>,
    config_seq: u32,
    exclusion_rev: u32,
    generation: i32,
    hotkey_started: bool,
}

impl Drop for CoordinatorInner {
    fn drop(&mut self) {
        stop_shell_worker(self);
        stop_watchdog_worker(self);
    }
}

/// Manages Deep Glass Shell worker lifecycle, SID-locked shared memory IPC, and emergency restore.
#[derive(Clone)]
pub struct GlassShellCoordinator {
    inner: Arc<Mutex<CoordinatorInner>>,
}

impl GlassShellCoordinator {
    pub fn new(root_dir: PathBuf) -> Self {
        let shell_shm = OwnedSharedRegion::create_or_open(
            SHELL_STATE_MAPPING_NAME,
            &WinThemeShellState::default(),
        )
        .ok();
        let hook_shm =
            OwnedSharedRegion::create_or_open(HOOK_MAP_MAPPING_NAME, &WinThemeHookMap::default())
                .ok();
        Self {
            inner: Arc::new(Mutex::new(CoordinatorInner {
                root_dir,
                shell_shm,
                hook_shm,
                shell_child: None,
                watchdog_child: None,
                config_seq: 1,
                exclusion_rev: 1,
                generation: 1,
                hotkey_started: false,
            })),
        }
    }

    /// Synchronizes current settings, appearance, and exclusion rules to shared memory and worker processes.
    pub fn sync_state(
        &self,
        shell: &ShellSettings,
        app: &AppSettings,
        exclusions: &[HookExclusionRule],
        effective_mode: ThemeMode,
        accent_hex: &str,
        bump_generation: bool,
    ) {
        let raw_assets = resolve_native_assets();
        let accent_bgr = parse_hex_rgb(accent_hex)
            .map(|(r, g, b)| (u32::from(b) << 16) | (u32::from(g) << 8) | u32::from(r))
            .unwrap_or(0x00D4_7800);

        let Ok(mut guard) = self.inner.lock() else {
            return;
        };
        guard.config_seq = guard.config_seq.saturating_add(1);
        guard.exclusion_rev = guard.exclusion_rev.saturating_add(1);
        if bump_generation {
            guard.generation = guard.generation.saturating_add(1);
        }

        let root_dir = guard.root_dir.clone();
        let need_worker = shell.glass_shell_enabled || shell.window_chrome_hook_enabled;
        let assets = if need_worker {
            stage_runtime_native_assets(&root_dir, &raw_assets)
        } else {
            raw_assets
        };
        write_excluded_windows_txt(&root_dir, exclusions);

        let (slots, slot_count) = pack_exclusion_slots(exclusions);
        let prev_hook = guard
            .hook_shm
            .as_ref()
            .map(|r| r.read())
            .unwrap_or_default();
        let next_hook = WinThemeHookMap {
            generation: guard.generation,
            hook_enabled: u32::from(shell.window_chrome_hook_enabled && assets.hook_dlls_ready()),
            is_dark: u32::from(matches!(effective_mode, ThemeMode::Dark)),
            dialog_theming: u32::from(shell.dialog_theming_enabled),
            rounded_corners: u32::from(shell.chrome_rounded_corners),
            refraction_strength: u32::from(shell.glass_refraction_strength.min(100)),
            accent_colorref: accent_bgr,
            exclusion_revision: guard.exclusion_rev,
            exclusion_count: slot_count,
            workarea_top_px: prev_hook.workarea_top_px,
            workarea_bottom_px: prev_hook.workarea_bottom_px,
            workarea_left_px: prev_hook.workarea_left_px,
            workarea_right_px: prev_hook.workarea_right_px,
            payload_path_64: fixed_path_520(assets.chrome_payload_64.as_deref()),
            payload_path_32: fixed_path_520(assets.chrome_payload_32.as_deref()),
            shell_hwnd: guard
                .shell_shm
                .as_ref()
                .map(|r| r.read().dock_hwnd)
                .unwrap_or(0),
            exclusions: slots,
            ..WinThemeHookMap::default()
        };
        if let Some(ref mut shm) = guard.hook_shm {
            shm.write(&next_hook);
        }

        let prev_shell = guard
            .shell_shm
            .as_ref()
            .map(|r| r.read())
            .unwrap_or_default();
        let next_shell = WinThemeShellState {
            config_seq: guard.config_seq,
            shell_enabled: u32::from(shell.glass_shell_enabled),
            top_menubar_enabled: u32::from(shell.top_menubar_enabled),
            dock_position: match shell.dock_position {
                DockPosition::Bottom => 0,
                DockPosition::Left => 1,
                DockPosition::Right => 2,
            },
            dock_icon_size: u32::from(shell.dock_icon_size.clamp(32, 72)),
            dock_magnification: u32::from(shell.dock_magnification),
            dock_auto_hide: u32::from(shell.dock_auto_hide),
            dock_smart_hide: u32::from(shell.dock_smart_hide),
            chrome_hook_enabled: u32::from(shell.window_chrome_hook_enabled),
            dialog_theming_enabled: u32::from(shell.dialog_theming_enabled),
            chrome_rounded_corners: u32::from(shell.chrome_rounded_corners),
            game_mode_auto_pause: u32::from(shell.game_mode_auto_pause),
            anti_freeze_guard: u32::from(app.anti_freeze_guard),
            ui_surface_style: match app.ui_surface_style {
                UiSurfaceStyle::Solid => 0,
                UiSurfaceStyle::LiquidGlass => 1,
                UiSurfaceStyle::Mica => 2,
            },
            glass_refraction_strength: u32::from(shell.glass_refraction_strength.min(100)),
            glass_frost: u32::from(app.liquid_glass_frost.min(100)),
            is_dark: u32::from(matches!(effective_mode, ThemeMode::Dark)),
            accent_colorref: accent_bgr,
            shell_pid: prev_shell.shell_pid,
            watchdog_pid: prev_shell.watchdog_pid,
            emergency_restore_requested: 0,
            active_hooks_count: prev_shell.active_hooks_count,
            dock_hwnd: prev_shell.dock_hwnd,
            menubar_hwnd: prev_shell.menubar_hwnd,
            last_heartbeat_epoch_ms: prev_shell.last_heartbeat_epoch_ms,
            ui_root_dir: fixed_path_260(&root_dir),
            ..WinThemeShellState::default()
        };
        if let Some(ref mut shm) = guard.shell_shm {
            shm.write(&next_shell);
        }

        if need_worker {
            if !guard.hotkey_started {
                guard.hotkey_started = true;
                watchdog::spawn_emergency_hotkey_listener();
            }
            ensure_watchdog_running(&mut guard);
            ensure_shell_worker_running(&mut guard, &assets);
            if !shell.glass_shell_enabled {
                signal_shell_wake_event();
                perform_taskbar_and_workarea_restore_only();
            }
        } else {
            stop_shell_worker(&mut guard);
            stop_watchdog_worker(&mut guard);
        }

        if bump_generation || !shell.window_chrome_hook_enabled {
            broadcast_chrome_undo_nonblocking();
        }
        signal_shell_wake_event();
    }

    pub fn is_worker_alive(&self) -> bool {
        let Ok(mut guard) = self.inner.lock() else {
            return true;
        };
        is_child_alive(&mut guard.shell_child)
    }

    pub fn trigger_hot_unhook(&self) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.exclusion_rev = guard.exclusion_rev.saturating_add(1);
            guard.generation = guard.generation.saturating_add(1);
            let rev = guard.exclusion_rev;
            let gen_val = guard.generation;
            if let Some(ref mut shm) = guard.hook_shm {
                let mut map = shm.read();
                map.exclusion_revision = rev;
                map.generation = gen_val;
                shm.write(&map);
            }
        }
        broadcast_chrome_undo_nonblocking();
        signal_shell_wake_event();
    }

    pub fn runtime_status(&self, exclusions: &[HookExclusionRule]) -> ShellRuntimeStatus {
        let assets = resolve_native_assets();
        let active_exclusions = exclusions.iter().filter(|r| r.enabled).count() as u32;
        let Ok(mut guard) = self.inner.lock() else {
            return ShellRuntimeStatus::default();
        };
        let shell_running = is_child_alive(&mut guard.shell_child);
        let watchdog_running = is_child_alive(&mut guard.watchdog_child);
        let active_hooks_count = guard
            .shell_shm
            .as_ref()
            .map(|r| r.read().active_hooks_count)
            .unwrap_or(0);
        ShellRuntimeStatus {
            shell_running,
            watchdog_running,
            shell_binary_ready: assets.shell_ready(),
            hook_dlls_ready: assets.hook_dlls_ready(),
            active_hooks_count,
            exclusion_rules_active: active_exclusions,
            hotkey_hint: "Ctrl+Alt+Shift+F11".to_string(),
        }
    }

    pub fn emergency_restore_and_stop(&self) {
        if let Ok(mut guard) = self.inner.lock() {
            if let Some(ref mut shm) = guard.shell_shm {
                let mut st = shm.read();
                st.shell_enabled = 0;
                st.chrome_hook_enabled = 0;
                st.emergency_restore_requested = 1;
                shm.write(&st);
            }
            if let Some(ref mut shm) = guard.hook_shm {
                let mut hm = shm.read();
                hm.hook_enabled = 0;
                hm.generation = hm.generation.saturating_add(1);
                shm.write(&hm);
            }
            stop_shell_worker(&mut guard);
        }
        perform_emergency_shell_restore();
    }
}

pub fn resolve_native_assets() -> ResolvedNativeAssets {
    let candidates = native_search_dirs();
    ResolvedNativeAssets {
        shell_exe: find_first_existing(&candidates, "wintheme-shell.exe"),
        hook_stub_64: find_first_existing(&candidates, "WinThemeHookStub64.dll"),
        hook_stub_32: find_first_existing(&candidates, "WinThemeHookStub32.dll"),
        chrome_payload_64: find_first_existing(&candidates, "WinThemeChrome64.dll"),
        chrome_payload_32: find_first_existing(&candidates, "WinThemeChrome32.dll"),
    }
}

fn native_search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            dirs.push(exe_dir.to_path_buf());
            dirs.push(exe_dir.join("native"));
            dirs.push(exe_dir.join("resources").join("native"));
            if let Some(parent) = exe_dir.parent() {
                dirs.push(parent.to_path_buf());
            }
        }
    }
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    dirs.push(manifest_dir.join("resources").join("native"));
    if let Ok(target_dir) = std::env::var("CARGO_TARGET_DIR") {
        let base = PathBuf::from(target_dir);
        dirs.push(base.join("release"));
        dirs.push(base.join("debug"));
    } else {
        dirs.push(manifest_dir.join("target").join("release"));
        dirs.push(manifest_dir.join("target").join("debug"));
    }
    dirs
}

fn find_first_existing(dirs: &[PathBuf], file_name: &str) -> Option<PathBuf> {
    dirs.iter()
        .map(|d| d.join(file_name))
        .find(|p| p.is_file())
}

/// Copies the pure-Rust shell binary and hook DLLs into `%LOCALAPPDATA%\WinTheme\native-runtime` when
/// missing or updated so `CreateProcess` and system-wide hook injection run under normal Medium-IL ACLs
/// without locking `resources\native\` during builds.
pub(crate) fn stage_runtime_native_assets(
    root_dir: &Path,
    source: &ResolvedNativeAssets,
) -> ResolvedNativeAssets {
    let runtime_dir = root_dir.join("native-runtime");
    if std::fs::create_dir_all(&runtime_dir).is_err() {
        return source.clone();
    }
    cleanup_stale_runtime_files(&runtime_dir);

    if let Some(shell_src) = source.shell_exe.as_deref() {
        if let Some(src_dir) = shell_src.parent() {
            let host32_src = src_dir.join("wintheme-hook-host32.exe");
            if host32_src.is_file() {
                let _ = copy_if_stale(&host32_src, &runtime_dir.join("wintheme-hook-host32.exe"));
            }
        }
    }

    ResolvedNativeAssets {
        shell_exe: stage_one_asset(source.shell_exe.as_deref(), &runtime_dir, "wintheme-shell.exe"),
        hook_stub_64: stage_one_asset(
            source.hook_stub_64.as_deref(),
            &runtime_dir,
            "WinThemeHookStub64.dll",
        ),
        hook_stub_32: stage_one_asset(
            source.hook_stub_32.as_deref(),
            &runtime_dir,
            "WinThemeHookStub32.dll",
        ),
        chrome_payload_64: stage_one_asset(
            source.chrome_payload_64.as_deref(),
            &runtime_dir,
            "WinThemeChrome64.dll",
        ),
        chrome_payload_32: stage_one_asset(
            source.chrome_payload_32.as_deref(),
            &runtime_dir,
            "WinThemeChrome32.dll",
        ),
    }
}

fn stage_one_asset(src: Option<&Path>, runtime_dir: &Path, file_name: &str) -> Option<PathBuf> {
    let src_path = src?;
    if !src_path.is_file() {
        return None;
    }
    let dst_path = runtime_dir.join(file_name);
    if copy_if_stale(src_path, &dst_path) || dst_path.is_file() {
        Some(dst_path)
    } else {
        Some(src_path.to_path_buf())
    }
}

fn copy_if_stale(src: &Path, dst: &Path) -> bool {
    let Ok(src_meta) = std::fs::metadata(src) else {
        return false;
    };
    if let Ok(dst_meta) = std::fs::metadata(dst) {
        let same_size = src_meta.len() == dst_meta.len();
        let same_mtime = src_meta.modified().ok() == dst_meta.modified().ok();
        if same_size && same_mtime {
            return true;
        }
    }
    if std::fs::copy(src, dst).is_ok() {
        return true;
    }
    // Mapped hook DLLs in running processes can be renamed aside on NTFS so the updated binary lands cleanly.
    if dst.exists() {
        if let Some(name) = dst.file_name().and_then(|n| n.to_str()) {
            let parked = dst.with_file_name(format!("{name}.stale.{}", std::process::id()));
            if std::fs::rename(dst, &parked).is_ok() {
                return std::fs::copy(src, dst).is_ok();
            }
        }
    }
    false
}

fn cleanup_stale_runtime_files(runtime_dir: &Path) {
    let Ok(entries) = std::fs::read_dir(runtime_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|name| name.contains(".stale."))
        {
            let _ = std::fs::remove_file(path);
        }
    }
}

fn ensure_shell_worker_running(guard: &mut CoordinatorInner, assets: &ResolvedNativeAssets) {
    if is_child_alive(&mut guard.shell_child) {
        return;
    }
    let Some(ref shell_exe) = assets.shell_exe else {
        return;
    };
    let mut cmd = Command::new(shell_exe);
    cmd.arg("--parent-pid").arg(std::process::id().to_string());
    apply_no_window_flags(&mut cmd);
    if let Ok(child) = cmd.spawn() {
        let pid = child.id();
        if let Some(ref mut shm) = guard.shell_shm {
            let mut st = shm.read();
            st.shell_pid = pid;
            shm.write(&st);
        }
        guard.shell_child = Some(child);
    }
}

fn ensure_watchdog_running(guard: &mut CoordinatorInner) {
    if is_child_alive(&mut guard.watchdog_child) {
        return;
    }
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let mut cmd = Command::new(exe);
    cmd.arg("--shell-watchdog")
        .arg(std::process::id().to_string());
    apply_no_window_flags(&mut cmd);
    if let Ok(child) = cmd.spawn() {
        let pid = child.id();
        if let Some(ref mut shm) = guard.shell_shm {
            let mut st = shm.read();
            st.watchdog_pid = pid;
            shm.write(&st);
        }
        guard.watchdog_child = Some(child);
    }
}

fn stop_shell_worker(guard: &mut CoordinatorInner) {
    if let Some(ref mut shm) = guard.hook_shm {
        let mut hm = shm.read();
        hm.hook_enabled = 0;
        hm.generation = hm.generation.saturating_add(1);
        shm.write(&hm);
    }
    if let Some(ref mut shm) = guard.shell_shm {
        let mut st = shm.read();
        st.shell_enabled = 0;
        st.chrome_hook_enabled = 0;
        st.emergency_restore_requested = 1;
        shm.write(&st);
    }
    signal_shell_wake_event();

    if let Some(mut child) = guard.shell_child.take() {
        for _ in 0..12 {
            if !matches!(child.try_wait(), Ok(None)) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        if matches!(child.try_wait(), Ok(None)) {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
    if let Some(ref mut shm) = guard.shell_shm {
        let mut st = shm.read();
        st.shell_pid = 0;
        st.active_hooks_count = 0;
        st.dock_hwnd = 0;
        st.menubar_hwnd = 0;
        st.emergency_restore_requested = 0;
        shm.write(&st);
    }
    perform_emergency_shell_restore();
}

fn stop_watchdog_worker(guard: &mut CoordinatorInner) {
    if let Some(mut child) = guard.watchdog_child.take() {
        let _ = child.kill();
        let _ = child.wait();
    }
    if let Some(ref mut shm) = guard.shell_shm {
        let mut st = shm.read();
        st.watchdog_pid = 0;
        shm.write(&st);
    }
}

fn is_child_alive(slot: &mut Option<Child>) -> bool {
    let Some(child) = slot.as_mut() else {
        return false;
    };
    matches!(child.try_wait(), Ok(None))
}

#[cfg(windows)]
fn apply_no_window_flags(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn apply_no_window_flags(_cmd: &mut Command) {}

fn fixed_path_520(path: Option<&Path>) -> [u16; 520] {
    let mut buf = [0u16; 520];
    if let Some(p) = path {
        write_utf16_fixed(&mut buf, &p.to_string_lossy());
    }
    buf
}

fn fixed_path_260(path: &Path) -> [u16; 260] {
    let mut buf = [0u16; 260];
    write_utf16_fixed(&mut buf, &path.to_string_lossy());
    buf
}
