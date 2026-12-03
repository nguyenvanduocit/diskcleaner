//! Desktop integration and platform-specific access checks.

use std::path::Path;
use std::process::Command;

#[cfg(target_os = "macos")]
pub const REVEAL_LABEL: &str = "Show in Finder";
#[cfg(windows)]
pub const REVEAL_LABEL: &str = "Show in Explorer";
#[cfg(target_os = "linux")]
pub const REVEAL_LABEL: &str = "Open in File Manager";

/// Whether the app can read its platform's guarded scan locations.
#[must_use]
pub fn granted(home: &Path) -> bool {
    #[cfg(target_os = "macos")]
    return std::fs::File::open(home.join("Library/Application Support/com.apple.TCC/TCC.db")).is_ok();
    #[cfg(not(target_os = "macos"))]
    {
        let _ = home;
        true
    }
}

/// Open System Settings at Full Disk Access on macOS.
pub fn open_settings() {
    #[cfg(target_os = "macos")]
    Command::new("/usr/bin/open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles")
        .spawn()
        .ok();
}

/// Show a path using the system's file manager.
pub fn reveal(path: &Path) {
    #[cfg(target_os = "macos")]
    Command::new("/usr/bin/open").arg("-R").arg(path).spawn().ok();
    #[cfg(windows)]
    {
        let mut selection = std::ffi::OsString::from("/select,");
        selection.push(path);
        Command::new("explorer.exe").arg(selection).spawn().ok();
    }
    #[cfg(target_os = "linux")]
    {
        let folder = if path.is_dir() { Some(path) } else { path.parent() };
        if let Some(folder) = folder {
            Command::new("xdg-open").arg(folder).spawn().ok();
        }
    }
}
