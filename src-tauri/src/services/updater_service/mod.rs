#[cfg(test)]
mod tests_updater_service;

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;

use crate::domain::settings_models::{UpdateCheckResult, DEFAULT_GITHUB_RELEASE_URL};
use crate::domain::{iso8601_now, WinThemeError};

const UPDATE_HTTP_TIMEOUT_SECS: u64 = 12;

/// Returns the fixed GitHub Releases API endpoint for `MinServices/WinTheme`.
pub fn resolve_effective_feed_url(_feed_url: &str) -> String {
    DEFAULT_GITHUB_RELEASE_URL.to_string()
}

/// Validates that a feed or download URL uses HTTP(S) without whitespace/control chars.
pub fn validate_http_url(raw_url: &str) -> Result<String, WinThemeError> {
    let trimmed = raw_url.trim();
    if trimmed.is_empty() {
        return Err(WinThemeError::InvalidInput("update URL is empty".to_string()));
    }
    let lower = trimmed.to_ascii_lowercase();
    if !lower.starts_with("https://") && !lower.starts_with("http://") {
        return Err(WinThemeError::UnsafePath(format!(
            "unsupported update URL scheme: {trimmed}"
        )));
    }
    if trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(WinThemeError::InvalidInput(
            "update URL must not contain whitespace or control characters".to_string(),
        ));
    }
    Ok(trimmed.to_string())
}

/// Compares semantic version tags (ported from DeskFrame Updater.IsNewerVersion).
pub fn is_newer_version(latest_tag: &str, current_ver: &str) -> bool {
    let clean_latest = normalize_version_str(latest_tag);
    let clean_current = normalize_version_str(current_ver);
    if clean_latest.is_empty() || clean_current.is_empty() {
        return false;
    }

    match (parse_numeric_parts(&clean_latest), parse_numeric_parts(&clean_current)) {
        (Some(latest_parts), Some(current_parts)) => {
            let max_len = latest_parts.len().max(current_parts.len());
            for idx in 0..max_len {
                let l = *latest_parts.get(idx).unwrap_or(&0);
                let c = *current_parts.get(idx).unwrap_or(&0);
                if l != c {
                    return l > c;
                }
            }
            false
        }
        _ => !clean_latest.eq_ignore_ascii_case(&clean_current),
    }
}

fn normalize_version_str(raw: &str) -> String {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let no_build = trimmed.split('+').next().unwrap_or(trimmed);
    no_build.split('-').next().unwrap_or(no_build).trim().to_string()
}

fn parse_numeric_parts(ver: &str) -> Option<Vec<u64>> {
    let mut parts = Vec::new();
    for segment in ver.split('.') {
        let num = segment.parse::<u64>().ok()?;
        parts.push(num);
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts)
    }
}

/// Parses either a GitHub Releases API response or an S3 latest.json manifest.
pub fn parse_release_manifest(
    json_raw: &str,
    current_version: &str,
    feed_url: &str,
    is_manual_check: bool,
) -> Result<UpdateCheckResult, WinThemeError> {
    let root: Value = serde_json::from_str(json_raw)?;
    let latest_version = first_non_empty_str(&root, &["tag_name", "version"])
        .ok_or_else(|| WinThemeError::InvalidInput("missing tag_name/version in release JSON".into()))?;
    let release_name = first_non_empty_str(&root, &["name", "title"])
        .unwrap_or_else(|| format!("WinTheme {latest_version}"));
    let release_notes = first_non_empty_str(&root, &["body", "notes", "description"])
        .unwrap_or_default();
    let published_at = first_non_empty_str(&root, &["published_at", "pub_date"])
        .unwrap_or_default();

    let (download_url, asset_file_name, installer_kind) = select_preferred_installer(&root);
    let has_update = is_newer_version(&latest_version, current_version) && !download_url.is_empty();
    let status_message = if has_update {
        format!("New version {latest_version} available ({installer_kind})")
    } else if is_newer_version(&latest_version, current_version) {
        format!("Version {latest_version} found, but no .msi/.exe asset was attached")
    } else {
        format!("Already up to date (v{current_version})")
    };

    Ok(UpdateCheckResult {
        current_version: current_version.to_string(),
        latest_version,
        release_name,
        release_notes,
        published_at,
        download_url,
        asset_file_name,
        installer_kind,
        has_update,
        is_manual_check,
        feed_url: feed_url.to_string(),
        checked_at: iso8601_now(),
        status_message,
    })
}

fn first_non_empty_str(obj: &Value, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(val) = obj.get(*key).and_then(|v| v.as_str()) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

/// Prioritizes `.msi` first, then `.exe` (mirroring DeskFrame Updater.cs).
fn select_preferred_installer(root: &Value) -> (String, String, String) {
    if let Some((url, name)) = find_asset_by_extension(root, ".msi") {
        return (url, name, "msi".to_string());
    }
    if let Some(msi_url) = first_non_empty_str(root, &["msi_url", "msiUrl"]) {
        let file = filename_from_url(&msi_url, "WinThemeSetup.msi");
        return (msi_url, file, "msi".to_string());
    }
    if let Some((url, name)) = find_asset_by_extension(root, ".exe") {
        return (url, name, "exe".to_string());
    }
    if let Some(exe_url) = first_non_empty_str(root, &["exe_url", "exeUrl"]) {
        let file = filename_from_url(&exe_url, "WinThemeSetup.exe");
        return (exe_url, file, "exe".to_string());
    }
    if let Some(direct) = first_non_empty_str(root, &["download_url", "downloadUrl"]) {
        let kind = detect_installer_kind(&direct, "");
        let file = filename_from_url(&direct, "WinTheme_Update");
        return (direct, file, kind);
    }
    if let Some((url, name)) = first_asset_entry(root) {
        let kind = detect_installer_kind(&url, &name);
        return (url, name, kind);
    }
    (String::new(), String::new(), "none".to_string())
}

fn find_asset_by_extension(root: &Value, ext: &str) -> Option<(String, String)> {
    let assets = root.get("assets")?.as_array()?;
    for asset in assets {
        let name = first_non_empty_str(asset, &["name"]).unwrap_or_default();
        let url = first_non_empty_str(asset, &["browser_download_url", "url", "download_url"])?;
        if name.to_ascii_lowercase().ends_with(ext) || url.to_ascii_lowercase().ends_with(ext) {
            let final_name = if name.is_empty() {
                filename_from_url(&url, "WinTheme_Update")
            } else {
                name
            };
            return Some((url, final_name));
        }
    }
    None
}

fn first_asset_entry(root: &Value) -> Option<(String, String)> {
    let first = root.get("assets")?.as_array()?.first()?;
    let url = first_non_empty_str(first, &["browser_download_url", "url", "download_url"])?;
    let name = first_non_empty_str(first, &["name"])
        .unwrap_or_else(|| filename_from_url(&url, "WinTheme_Update"));
    Some((url, name))
}

fn filename_from_url(url: &str, fallback: &str) -> String {
    let without_query = url.split('?').next().unwrap_or(url);
    without_query
        .rsplit('/')
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback)
        .to_string()
}

fn detect_installer_kind(url: &str, file_name: &str) -> String {
    let lower_name = file_name.to_ascii_lowercase();
    let lower_url = url.split('?').next().unwrap_or(url).to_ascii_lowercase();
    if lower_name.ends_with(".msi") || lower_url.ends_with(".msi") {
        "msi".to_string()
    } else if lower_name.ends_with(".exe") || lower_url.ends_with(".exe") {
        "exe".to_string()
    } else {
        "none".to_string()
    }
}

/// Checks either a GitHub Releases API or S3 latest.json endpoint for updates.
pub async fn check_for_updates(
    feed_url: &str,
    is_manual_check: bool,
) -> Result<UpdateCheckResult, WinThemeError> {
    let effective_url = validate_http_url(&resolve_effective_feed_url(feed_url))?;
    let current_version = env!("CARGO_PKG_VERSION").to_string();

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(UPDATE_HTTP_TIMEOUT_SECS))
        .user_agent(format!("WinTheme/{current_version}"))
        .build()
        .map_err(|e| WinThemeError::Win32(format!("failed creating update HTTP client: {e}")))?;

    let response = client
        .get(&effective_url)
        .header("Accept", "application/vnd.github+json, application/json")
        .send()
        .await
        .map_err(|e| WinThemeError::Win32(format!("update check request failed: {e}")))?;

    let status = response.status();
    if status.as_u16() == 404 {
        return Ok(UpdateCheckResult {
            current_version: current_version.clone(),
            latest_version: current_version,
            release_name: String::new(),
            release_notes: String::new(),
            published_at: String::new(),
            download_url: String::new(),
            asset_file_name: String::new(),
            installer_kind: "none".to_string(),
            has_update: false,
            is_manual_check,
            feed_url: effective_url,
            checked_at: iso8601_now(),
            status_message: "HTTP 404: No release published at this endpoint yet.".to_string(),
        });
    }

    if !status.is_success() {
        return Err(WinThemeError::Win32(format!(
            "update feed returned HTTP {status}"
        )));
    }

    let body = response
        .text()
        .await
        .map_err(|e| WinThemeError::Win32(format!("failed reading update response body: {e}")))?;

    parse_release_manifest(&body, &current_version, &effective_url, is_manual_check)
}

/// Downloads the `.msi` or `.exe` installer package to `%TEMP%` and launches the installer script.
pub async fn download_and_apply_update(
    download_url: &str,
    asset_file_name: &str,
    latest_version: &str,
) -> Result<String, WinThemeError> {
    let valid_url = validate_http_url(download_url)?;
    let kind = detect_installer_kind(&valid_url, asset_file_name);
    let extension = match kind.as_str() {
        "msi" => ".msi",
        "exe" => ".exe",
        _ => {
            return Err(WinThemeError::InvalidInput(
                "update asset must be a .msi or .exe installer".to_string(),
            ))
        }
    };

    let safe_tag: String = latest_version
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let tag_part = if safe_tag.is_empty() { "latest" } else { &safe_tag };
    let temp_installer = std::env::temp_dir().join(format!("WinTheme_Update_{tag_part}{extension}"));

    let current_version = env!("CARGO_PKG_VERSION");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(120))
        .user_agent(format!("WinTheme/{current_version}"))
        .build()
        .map_err(|e| WinThemeError::Win32(format!("failed creating download client: {e}")))?;

    let resp = client
        .get(&valid_url)
        .send()
        .await
        .map_err(|e| WinThemeError::Win32(format!("installer download failed: {e}")))?;
    if !resp.status().is_success() {
        return Err(WinThemeError::Win32(format!(
            "installer download returned HTTP {}",
            resp.status()
        )));
    }

    let bytes = resp
        .bytes()
        .await
        .map_err(|e| WinThemeError::Win32(format!("failed streaming installer bytes: {e}")))?;
    std::fs::write(&temp_installer, &bytes)?;

    launch_downloaded_installer(&temp_installer, &kind)?;
    Ok(temp_installer.to_string_lossy().to_string())
}

fn launch_downloaded_installer(installer_path: &Path, kind: &str) -> Result<(), WinThemeError> {
    #[cfg(windows)]
    {
        launch_windows_update_script(installer_path, kind)
    }
    #[cfg(not(windows))]
    {
        let _ = (installer_path, kind);
        Ok(())
    }
}

#[cfg(windows)]
fn launch_windows_update_script(installer_path: &Path, kind: &str) -> Result<(), WinThemeError> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let current_exe: PathBuf = std::env::current_exe().map_err(WinThemeError::Io)?;
    let exe_name = current_exe
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("wintheme.exe");
    let temp_str = installer_path.to_string_lossy();
    let current_str = current_exe.to_string_lossy();

    let (script_name, install_line) = if kind == "msi" {
        (
            "wintheme_msi_update.cmd",
            format!("start /wait msiexec.exe /i \"{temp_str}\" /passive"),
        )
    } else {
        (
            "wintheme_exe_update.cmd",
            format!("start /wait \"\" \"{temp_str}\""),
        )
    };

    let script_path = std::env::temp_dir().join(script_name);
    let script_body = format!(
        "@echo off\r\n\
timeout /t 1 /nobreak >nul\r\n\
taskkill /F /IM \"{exe_name}\" /T >nul 2>&1\r\n\
{install_line}\r\n\
timeout /t 1 /nobreak >nul\r\n\
start \"\" \"{current_str}\" --updated\r\n\
exit\r\n"
    );
    std::fs::write(&script_path, script_body)?;

    if kind == "msi" {
        if let Ok(()) = launch_script_elevated(&script_path) {
            return Ok(());
        }
    }

    Command::new("cmd.exe")
        .args(["/C", &script_path.to_string_lossy()])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(WinThemeError::Io)?;
    Ok(())
}

#[cfg(windows)]
fn launch_script_elevated(script_path: &Path) -> Result<(), WinThemeError> {
    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

    let verb: Vec<u16> = "runas\0".encode_utf16().collect();
    let file: Vec<u16> = script_path
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let hinst = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(verb.as_ptr()),
            PCWSTR(file.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_HIDE,
        )
    };
    if (hinst.0 as isize) <= 32 {
        return Err(WinThemeError::Win32("ShellExecuteW runas failed".to_string()));
    }
    Ok(())
}
