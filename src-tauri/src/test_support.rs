use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// Creates an isolated temporary test directory inside the system temp folder.
pub fn create_temp_test_dir(prefix: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "wintheme_test_{prefix}_{}_{}",
        std::process::id(),
        nanos
    ));
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// Cleans up a temporary test directory created by unit tests.
pub fn remove_temp_test_dir(path: &PathBuf) {
    let _ = std::fs::remove_dir_all(path);
}
