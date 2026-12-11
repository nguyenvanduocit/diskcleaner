//! Removal, held to the user's home folder.

use std::fs;
use std::path::Path;

use crate::scan::disk_usage;
use crate::{Item, Removal, docker};

/// What a cleaning did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Bytes that were on disk under what was removed.
    pub freed: u64,
    /// Entries that could not be removed (in use, no permission), with the reason.
    pub failed: Vec<String>,
}

/// Why `path` may not be removed, or `None` when it may: it must exist, resolve (through symlinks) to somewhere
/// strictly inside `home`, and not be `home` or a direct child of it that holds the user's own files.
#[must_use]
pub fn refusal(path: &Path, home: &Path) -> Option<String> {
    #[cfg(windows)]
    if fs::symlink_metadata(path).is_ok_and(|m| crate::platform::is_link(&m)) {
        return Some(format!("{} is a reparse point", path.display()));
    }
    let Ok(real) = fs::canonicalize(path) else {
        return Some(format!("{} does not exist", path.display()));
    };
    let Ok(home) = fs::canonicalize(home) else {
        return Some("the home folder cannot be resolved".to_owned());
    };
    if real == home || !real.starts_with(&home) {
        return Some(format!("{} is not inside the home folder", real.display()));
    }
    const KEPT: [&str; 11] = [
        "Documents", "Desktop", "Downloads", "Pictures", "Movies", "Music", "Library", "Applications", "AppData", ".config", ".local",
    ];
    let depth = real.strip_prefix(&home).map_or(0, |rest| rest.components().count());
    let top = real.strip_prefix(&home).ok().and_then(|r| r.components().next());
    const HOLDERS: [&str; 4] = ["Application Support", "Containers", "Group Containers", "Keychains"];
    if HOLDERS.iter().any(|h| real == home.join("Library").join(h)) {
        return Some(format!("{} holds every app's data", real.display()));
    }
    if depth == 1 && top.is_some_and(|c| KEPT.iter().any(|k| c.as_os_str() == *k)) {
        return Some(format!("{} holds your own files", real.display()));
    }
    None
}

/// Remove what `item` stands for: the directory itself if `item.whole`, otherwise everything inside it. Each failure
/// is reported and the rest carries on.
pub fn remove(item: &Item, home: &Path) -> Report {
    let mut report = Report::default();
    let docker_args: Option<Vec<&str>> = match &item.removal {
        Removal::DockerImage(id) => Some(vec!["rmi", id]),
        Removal::DockerCache => Some(vec!["builder", "prune", "-af"]),
        Removal::Contents | Removal::Whole | Removal::ReviewedFile { .. } => None,
    };
    if let Some(args) = docker_args {
        match docker::binary(home).ok_or_else(|| "docker was not found".to_owned()).and_then(|d| docker::run(&d, &args)) {
            Ok(_) => report.freed = item.size,
            Err(e) => report.failed.push(format!("{}: {e}", item.name)),
        }
        return report;
    }
    if let Some(why) = refusal(&item.path, home) {
        report.failed.push(why);
        return report;
    }
    if let Removal::ReviewedFile {len, modified, keep} = &item.removal {
        let unchanged = fs::symlink_metadata(&item.path).is_ok_and(|m| m.is_file() && !crate::platform::is_link(&m)
            && m.len() == *len && m.modified().ok().as_ref() == Some(modified));
        if !unchanged || keep.as_ref().is_some_and(|p| !crate::inventory::equal(p,&item.path,&||false).unwrap_or(false)) {
            report.failed.push(format!("{} changed since review",item.path.display()));
        } else if let Err(e)=fs::remove_file(&item.path) { report.failed.push(e.to_string()); }
        else { report.freed=item.size; }
    } else if item.removal == Removal::Whole {
        take(&item.path, &mut report);
    } else {
        match fs::read_dir(&item.path) {
            Ok(entries) => {
                for entry in entries.flatten() {
                    take(&entry.path(), &mut report);
                }
            }
            Err(e) => report.failed.push(format!("{}: {e}", item.path.display())),
        }
    }
    report
}

/// Bytes of `item` still on disk, after a removal that did not finish.
#[must_use]
pub fn left(item: &Item) -> u64 {
    match item.removal {
        Removal::DockerImage(_) | Removal::DockerCache => item.size,
        Removal::Whole | Removal::ReviewedFile { .. } => disk_usage(&item.path, &|| false),
        // The directory itself stays.
        Removal::Contents => fs::read_dir(&item.path)
            .map(|entries| entries.flatten().map(|e| disk_usage(&e.path(), &|| false)).sum())
            .unwrap_or(0),
    }
}

/// Remove one entry, counting its size first. A symlink is removed as a link: what it points to is not touched.
fn take(path: &Path, report: &mut Report) {
    let size = disk_usage(path, &|| false);
    let removed = match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(e) => Err(e),
    };
    match removed {
        Ok(()) => report.freed = report.freed.saturating_add(size),
        Err(e) => report.failed.push(format!("{}: {e}", path.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Risk;

    fn item(path: std::path::PathBuf, whole: bool) -> Item {
        let removal = if whole { Removal::Whole } else { Removal::Contents };
        Item {
            id: path.display().to_string(),
            group: "test",
            name: "test".to_owned(),
            path,
            size: 0,
            risk: Risk::Safe,
            removal,
        }
    }

    fn fresh(name: &str) -> std::path::PathBuf {
        let home = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/target/test-tmp")).join(name);
        fs::remove_dir_all(&home).ok();
        fs::create_dir_all(&home).unwrap();
        home
    }

    #[test]
    fn contents_go_and_the_directory_stays() {
        let home = fresh("clean-contents");
        let cache = home.join("Library/Caches");
        fs::create_dir_all(cache.join("app/deep")).unwrap();
        fs::write(cache.join("app/deep/blob"), vec![0_u8; 50_000]).unwrap();
        fs::write(cache.join("loose"), b"x").unwrap();
        let report = remove(&item(cache.clone(), false), &home);
        assert!(report.failed.is_empty(), "{:?}", report.failed);
        assert!(report.freed >= 50_000);
        assert!(cache.is_dir());
        assert_eq!(fs::read_dir(&cache).unwrap().count(), 0);
    }

    #[test]
    fn a_whole_item_removes_the_directory() {
        let home = fresh("clean-whole");
        let modules = home.join("projects/web/node_modules");
        fs::create_dir_all(modules.join("dep")).unwrap();
        let report = remove(&item(modules.clone(), true), &home);
        assert!(report.failed.is_empty());
        assert!(!modules.exists());
    }

    #[test]
    #[cfg(unix)]
    fn a_symlink_out_of_home_is_never_followed() {
        let home = fresh("clean-link");
        let outside = fresh("clean-link-outside");
        fs::write(outside.join("precious"), b"keep").unwrap();
        fs::create_dir_all(home.join("Library/Caches")).unwrap();
        std::os::unix::fs::symlink(&outside, home.join("Library/Caches/escape")).unwrap();
        let report = remove(&item(home.join("Library/Caches"), false), &home);
        assert!(report.failed.is_empty(), "{:?}", report.failed);
        assert!(outside.join("precious").is_file(), "the link's target was emptied");
        // A target that resolves outside home is refused outright.
        std::os::unix::fs::symlink(&outside, home.join("sneaky")).unwrap();
        assert!(!remove(&item(home.join("sneaky"), false), &home).failed.is_empty());
        assert!(outside.join("precious").is_file());
    }

    #[test]
    fn home_and_the_users_own_folders_are_refused() {
        let home = fresh("clean-refuse");
        fs::create_dir_all(home.join("Documents")).unwrap();
        fs::write(home.join("Documents/thesis"), b"x").unwrap();
        for path in [home.clone(), home.join("Documents"), home.join("missing")] {
            assert!(refusal(&path, &home).is_some(), "{}", path.display());
        }
        assert!(!remove(&item(home.join("Documents"), false), &home).failed.is_empty());
        assert!(home.join("Documents/thesis").is_file());
    }
}
