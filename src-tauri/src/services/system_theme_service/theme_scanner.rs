use std::path::{Path, PathBuf};

use crate::domain::theme_models::{BuiltinThemeCategory, WindowsBuiltinTheme};

use super::theme_ini_parser::{
    decode_theme_file_bytes, parse_theme_ini_content, validate_safe_file_path,
};

/// Scans standard Windows theme directories and parses discovered `.theme` packs safely.
pub fn scan_windows_themes(active_theme_path: &str) -> Vec<WindowsBuiltinTheme> {
    let dirs = collect_standard_theme_dirs();
    let mut results = Vec::new();
    let mut seen_paths = std::collections::HashSet::new();

    for (dir, category) in dirs {
        collect_themes_in_dir(&dir, category, active_theme_path, &mut seen_paths, &mut results);
    }

    results.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    results
}

fn collect_standard_theme_dirs() -> Vec<(PathBuf, BuiltinThemeCategory)> {
    let system_root = std::env::var("SystemRoot")
        .or_else(|_| std::env::var("WINDIR"))
        .unwrap_or_else(|_| "C:\\Windows".to_string());
    let local_app_data = std::env::var("LOCALAPPDATA").unwrap_or_default();

    let mut dirs = vec![
        (
            PathBuf::from(&system_root).join("Resources").join("Themes"),
            BuiltinThemeCategory::System,
        ),
        (
            PathBuf::from(&system_root)
                .join("Resources")
                .join("Ease of Access Themes"),
            BuiltinThemeCategory::EaseOfAccess,
        ),
    ];

    if !local_app_data.is_empty() {
        dirs.push((
            PathBuf::from(local_app_data)
                .join("Microsoft")
                .join("Windows")
                .join("Themes"),
            BuiltinThemeCategory::UserInstalled,
        ));
    }
    dirs
}

fn collect_themes_in_dir(
    dir: &Path,
    category: BuiltinThemeCategory,
    active_theme_path: &str,
    seen_paths: &mut std::collections::HashSet<String>,
    out: &mut Vec<WindowsBuiltinTheme>,
) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(theme) = try_parse_theme_entry(&path, category, active_theme_path, seen_paths) else {
            continue;
        };
        out.push(theme);
    }
}

fn try_parse_theme_entry(
    path: &Path,
    category: BuiltinThemeCategory,
    active_theme_path: &str,
    seen_paths: &mut std::collections::HashSet<String>,
) -> Option<WindowsBuiltinTheme> {
    let is_theme = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|ext| ext.eq_ignore_ascii_case("theme"))
        .unwrap_or(false);
    if !is_theme || !path.is_file() {
        return None;
    }

    let safe_path = validate_safe_file_path(path).ok()?;
    let norm = safe_path.to_string_lossy().to_ascii_lowercase();
    if !seen_paths.insert(norm) {
        return None;
    }

    let raw_bytes = std::fs::read(&safe_path).ok()?;
    let decoded = decode_theme_file_bytes(&raw_bytes);
    Some(parse_theme_ini_content(
        &decoded,
        &safe_path,
        category,
        active_theme_path,
    ))
}
