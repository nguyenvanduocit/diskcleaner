//! Known locations for app data, caches and developer tools.
//!
//! Directories under the home folder, grouped. A [`Shape::Contents`] place is one item whose inside is removed; a
//! [`Shape::Children`] place lists each large entry in it as an item of its own, so one model or one app's data can
//! be chosen. No place holds another, so a byte is counted once.

use std::path::{Path, PathBuf};

use crate::Risk;

pub const DEV: &str = "Developer";
pub const AI: &str = "AI models";
pub const APPS: &str = "App data";
pub const SYSTEM: &str = "System";
pub const DOCKER: &str = "Docker";
pub const PROJECTS: &str = "Projects";
pub const INSTALLERS: &str = "Installers";
/// Places Claude Code suggested that the rules do not know (see [`crate::claude`]).
pub const SUGGESTED: &str = "Suggested";

/// The groups, as the window's filter shows them.
pub const GROUPS: [&str; 8] = [SYSTEM, DEV, PROJECTS, DOCKER, AI, APPS, INSTALLERS, SUGGESTED];

/// What of a place is offered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Contents,
    Children,
}

pub struct Category {
    pub name: &'static str,
    pub group: &'static str,
    /// Directories under the home folder.
    pub paths: &'static [&'static str],
    pub risk: Risk,
    pub shape: Shape,
    /// macOS asks before another app reads these: only looked in with Full Disk Access.
    pub guarded: bool,
}

const fn cache(name: &'static str, group: &'static str, paths: &'static [&'static str]) -> Category {
    Category { name, group, paths, risk: Risk::Safe, shape: Shape::Contents, guarded: false }
}

const fn each(name: &'static str, group: &'static str, paths: &'static [&'static str]) -> Category {
    Category { name, group, paths, risk: Risk::Review, shape: Shape::Children, guarded: false }
}

pub const CATEGORIES: &[Category] = &[
#[cfg(target_os = "macos")]
    cache("App caches", SYSTEM, &["Library/Caches"]),
#[cfg(target_os = "macos")]
    cache("Logs", SYSTEM, &["Library/Logs"]),
#[cfg(target_os = "macos")]
    Category { risk: Risk::Review, ..cache("Trash", SYSTEM, &[".Trash"]) },
#[cfg(target_os = "macos")]
    cache("Xcode DerivedData", DEV, &["Library/Developer/Xcode/DerivedData"]),
#[cfg(target_os = "macos")]
    Category { risk: Risk::Review, ..cache("Xcode device support", DEV, &["Library/Developer/Xcode/iOS DeviceSupport"]) },
#[cfg(target_os = "macos")]
    cache("Simulator caches", DEV, &["Library/Developer/CoreSimulator/Caches"]),
#[cfg(target_os = "macos")]
    each("Simulator device", DEV, &["Library/Developer/CoreSimulator/Devices"]),
    cache("Cargo downloads", DEV, &[".cargo/registry/cache", ".cargo/registry/src", ".cargo/git/checkouts"]),
    cache("Node package caches", DEV, &[".npm/_cacache", ".yarn/cache", ".bun/install/cache", ".local/share/pnpm/store"]),
    #[cfg(target_os = "macos")]
    cache("Node package caches", DEV, &["Library/pnpm/store"]),
    cache("Gradle caches", DEV, &[".gradle/caches"]),
    each("Rust toolchain", DEV, &[".rustup/toolchains"]),
    each("Node version", DEV, &[".nvm/versions/node"]),
    #[cfg(target_os = "macos")]
    each("Android SDK", DEV, &["Library/Android/sdk"]),
    #[cfg(target_os = "linux")]
    each("Android SDK", DEV, &["Android/Sdk"]),
    #[cfg(windows)]
    each("Android SDK", DEV, &["AppData/Local/Android/Sdk"]),
    #[cfg(target_os = "linux")]
    cache("App caches", SYSTEM, &[".cache/mozilla", ".cache/chromium", ".cache/google-chrome", ".cache/mesa_shader_cache"]),
    #[cfg(windows)]
    cache("Browser caches", SYSTEM, &["AppData/Local/Google/Chrome/User Data/Default/Cache", "AppData/Local/Microsoft/Edge/User Data/Default/Cache"]),
    #[cfg(windows)]
    cache("Package caches", DEV, &["AppData/Local/npm-cache", "AppData/Local/pip/Cache", "AppData/Local/pnpm/store"]),
    #[cfg(target_os = "linux")]
    Category { risk: Risk::Review, ..cache("Trash", SYSTEM, &[".local/share/Trash/files"]) },
    each("Ollama", AI, &[".ollama/models"]),
    each("LM Studio", AI, &[".lmstudio/models", ".cache/lm-studio/models"]),
    each("Hugging Face", AI, &[".cache/huggingface/hub", ".cache/huggingface/xet"]),
    each("LocalAI", AI, &["LocalAI/models"]),
    each("Cache", DEV, &[".cache/uv", ".cache/pip", ".cache/torch", ".cache/whisper", ".cache/puppeteer", ".cache/ms-playwright"]),
#[cfg(target_os = "macos")]
    each("App support", APPS, &["Library/Application Support"]),
#[cfg(target_os = "macos")]
    Category { guarded: true, ..each("Sandboxed app", APPS, &["Library/Containers"]) },
#[cfg(target_os = "macos")]
    Category { guarded: true, ..each("App group", APPS, &["Library/Group Containers"]) },
];

/// Entries never offered: a container runtime's disk (every container and volume at once), and what macOS itself
/// keeps. Matched against an entry's name, as a part of it.
pub const NEVER: &[&str] = &["orbstack", "OrbStack", "com.docker", "com.apple", "group.com.apple", "CloudDocs", "MobileSync"];

/// What a cache is, in a line, by the name of its item.
#[must_use]
pub fn about(item: &str) -> Option<&'static str> {
    let name = item.split(':').next().unwrap_or(item);
    Some(match name {
        "App caches" => "Files apps keep to start faster. They are made again as needed.",
        "Logs" => "Old diagnostic logs of your apps.",
        "Trash" => "What you already threw away.",
        "Xcode DerivedData" => "Build output Xcode recreates on the next build.",
        "Xcode device support" => "Symbols of devices you plugged in. Copied again next time.",
        "Simulator caches" => "Caches of the iOS simulators. Their data is kept.",
        "Cargo downloads" => "Downloaded crates. Cargo fetches them again.",
        "Node package caches" => "npm, Yarn, pnpm and Bun downloads.",
        "Gradle caches" => "Downloaded dependencies and build caches.",
        _ => return None,
    })
}

/// The directories of `category` that exist under `home`.
#[must_use]
pub fn targets(category: &Category, home: &Path) -> Vec<PathBuf> {
    category.paths.iter().map(|p| home.join(p)).filter(|p| std::fs::symlink_metadata(p).is_ok_and(|m| crate::platform::can_descend(&m))).collect()
}

/// The entries of a [`Shape::Children`] directory that may be offered.
#[must_use]
pub fn children(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|e| e.metadata().is_ok_and(|m| !crate::platform::is_link(&m)))
        .filter(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            !name.starts_with('.') && !NEVER.iter().any(|n| name.contains(n))
        })
        .map(|e| e.path())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_relative_and_do_not_overlap() {
        let all: Vec<&str> = CATEGORIES.iter().flat_map(|c| c.paths.iter().copied()).collect();
        for a in &all {
            assert!(!a.starts_with('/') && !a.contains(".."), "{a}");
            assert_eq!(all.iter().filter(|b| b == &a).count(), 1, "{a} twice");
            assert!(!all.iter().any(|b| b.starts_with(&format!("{a}/"))), "{a} holds another");
        }
        assert!(CATEGORIES.iter().all(|c| GROUPS.contains(&c.group)));
    }

    #[test]
    fn a_container_runtime_and_apples_data_are_never_offered() {
        let dir = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/target/test-tmp/children"));
        std::fs::remove_dir_all(dir).ok();
        for name in ["HUAQ24HBR6.dev.orbstack", "com.docker.docker", "com.apple.wallpaper", "SomeGame"] {
            std::fs::create_dir_all(dir.join(name)).unwrap();
        }
        assert_eq!(children(dir), vec![dir.join("SomeGame")]);
    }
}
