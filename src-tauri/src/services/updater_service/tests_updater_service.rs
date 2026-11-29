use crate::domain::settings_models::DEFAULT_GITHUB_RELEASE_URL;

use super::{
    is_newer_version, parse_release_manifest, resolve_effective_feed_url, validate_http_url,
};

#[test]
fn compares_semver_tags_accurately() {
    assert!(is_newer_version("v0.2.0", "0.1.0"));
    assert!(is_newer_version("1.45.5", "1.45.4"));
    assert!(is_newer_version("v1.0.0-rc.1", "0.9.9"));
    assert!(!is_newer_version("v0.1.0", "0.1.0"));
    assert!(!is_newer_version("0.0.9", "0.1.0"));
}

#[test]
fn parses_github_release_json_prioritizing_msi_over_exe() {
    let github_json = r#"{
        "tag_name": "v0.2.0",
        "name": "WinTheme v0.2.0",
        "body": "Installer & auto-updater",
        "published_at": "2026-11-29T08:00:00Z",
        "assets": [
            {
                "name": "WinTheme_0.2.0_x64-setup.exe",
                "browser_download_url": "https://github.com/MinServices/WinTheme/releases/download/v0.2.0/WinTheme_0.2.0_x64-setup.exe"
            },
            {
                "name": "WinTheme_0.2.0_x64_en-US.msi",
                "browser_download_url": "https://github.com/MinServices/WinTheme/releases/download/v0.2.0/WinTheme_0.2.0_x64_en-US.msi"
            }
        ]
    }"#;

    let res = parse_release_manifest(
        github_json,
        "0.1.0",
        DEFAULT_GITHUB_RELEASE_URL,
        true,
    )
    .expect("parse github release json");

    assert!(res.has_update);
    assert_eq!(res.latest_version, "v0.2.0");
    assert_eq!(res.installer_kind, "msi");
    assert_eq!(res.asset_file_name, "WinTheme_0.2.0_x64_en-US.msi");
    assert!(res.download_url.ends_with(".msi"));

    let exe_only_json = r#"{
        "tag_name": "v0.2.0",
        "name": "WinTheme v0.2.0",
        "body": "Setup exe only",
        "assets": [
            {
                "name": "WinTheme_0.2.0_x64-setup.exe",
                "browser_download_url": "https://github.com/MinServices/WinTheme/releases/download/v0.2.0/WinTheme_0.2.0_x64-setup.exe"
            }
        ]
    }"#;
    let exe_res = parse_release_manifest(
        exe_only_json,
        "0.1.0",
        DEFAULT_GITHUB_RELEASE_URL,
        false,
    )
    .expect("parse exe fallback json");
    assert!(exe_res.has_update);
    assert_eq!(exe_res.installer_kind, "exe");
    assert_eq!(exe_res.asset_file_name, "WinTheme_0.2.0_x64-setup.exe");
}

#[test]
fn enforces_fixed_minservices_wintheme_github_url() {
    assert_eq!(
        DEFAULT_GITHUB_RELEASE_URL,
        "https://api.github.com/repos/MinServices/WinTheme/releases/latest"
    );
    assert_eq!(
        resolve_effective_feed_url("https://example.com/custom.json"),
        DEFAULT_GITHUB_RELEASE_URL
    );
    assert_eq!(resolve_effective_feed_url(""), DEFAULT_GITHUB_RELEASE_URL);
    assert!(validate_http_url("file:///C:/bad.json").is_err());
    assert!(validate_http_url(DEFAULT_GITHUB_RELEASE_URL).is_ok());
}
