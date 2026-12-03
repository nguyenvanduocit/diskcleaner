//! How much disk a path holds, and the walk over everything that can be offered.

use std::cell::Cell;
use std::collections::HashSet;
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::time::{Duration, Instant};

use crate::catalog::{self, CATEGORIES, DOCKER, INSTALLERS, PROJECTS, Shape};
use crate::{Item, Removal, Risk, artifacts, docker, platform};

#[cfg(target_os = "macos")]
mod bulk;

/// Project artifacts are looked for this deep under the root.
const ARTIFACT_DEPTH: usize = 5;
/// An entry smaller than this is not worth choosing on its own.
const WORTH_LISTING: u64 = 50 * 1024 * 1024;
/// Folders macOS guards with a prompt that holds the walk until answered: left out without Full Disk Access.
#[cfg(target_os = "macos")]
const GUARDED: &[&str] = &["Desktop", "Documents", "Downloads", "Movies", "Music", "Pictures"];
#[cfg(not(target_os = "macos"))]
const GUARDED: &[&str] = &[];
#[cfg(target_os = "macos")]
const INSTALLER_EXTENSIONS: &[&str] = &["dmg", "iso", "pkg", "xip", "ipsw"];
#[cfg(target_os = "linux")]
const INSTALLER_EXTENSIONS: &[&str] = &["appimage", "deb", "rpm", "iso"];
#[cfg(windows)]
const INSTALLER_EXTENSIONS: &[&str] = &["msi", "msix", "msixbundle", "iso"];

pub enum Event<'a> {
    /// The path being read now, at most ten a second.
    Reading(&'a Path),
    Found(Item),
    /// Steps done, and in all.
    Step(usize, usize),
}

/// The volume holding `path`: total bytes and free bytes.
#[cfg(unix)]
#[must_use]
pub fn volume(path: &Path) -> Option<(u64, u64)> {
    let out = std::process::Command::new("df")
        .arg("-kP")
        .env("LC_ALL", "C")
        .arg(path)
        .output()
        .ok()?;
    let out = String::from_utf8(out.stdout).ok()?;
    let fields: Vec<_> = out.lines().nth(1)?.split_whitespace().collect();
    let percent = fields
        .iter()
        .enumerate()
        .skip(4)
        .find(|(_, field)| field.ends_with('%'))?
        .0;
    let all: u64 = fields[percent - 3].parse().ok()?;
    let free: u64 = fields[percent - 1].parse().ok()?;
    Some((all.saturating_mul(1024), free.saturating_mul(1024)))
}

#[cfg(windows)]
pub fn volume(path: &Path) -> Option<(u64, u64)> {
    platform::windows::volume(path)
}

fn leaf(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

fn on_disk(group: &'static str, name: String, path: &Path, size: u64, risk: Risk, removal: Removal) -> Item {
    Item {
        id: path.display().to_string(),
        group,
        name,
        path: path.to_path_buf(),
        size,
        risk,
        removal,
    }
}

/// Everything that can be offered: the catalog under `home`, Docker, installer files, and artifacts under `root`.
/// `full_access` says whether guarded folders may be read without macOS stopping to ask.
pub fn all(home: &Path, root: &Path, full_access: bool, stop: &dyn Fn() -> bool, emit: &mut dyn FnMut(Event<'_>)) {
    scan(home, root, full_access, false, stop, emit);
}

/// Like [`all`], with full-depth project discovery within the selected root.
pub fn deep(home: &Path, root: &Path, full_access: bool, stop: &dyn Fn() -> bool, emit: &mut dyn FnMut(Event<'_>)) {
    scan(home, root, full_access, true, stop, emit);
}

fn scan(
    home: &Path,
    root: &Path,
    full_access: bool,
    deep: bool,
    stop: &dyn Fn() -> bool,
    emit: &mut dyn FnMut(Event<'_>),
) {
    let last = Cell::new(None::<Instant>);
    // `emit` is shared by the ticks inside a walk and the finds after it.
    let emit = std::cell::RefCell::new(emit);
    let send = |event: Event<'_>| {
        if !stop() {
            (emit.borrow_mut())(event);
        }
    };
    let reading = |p: &Path| {
        if last.get().is_none_or(|at| at.elapsed() >= Duration::from_millis(100)) {
            last.set(Some(Instant::now()));
            send(Event::Reading(p));
        }
    };
    let size_of = |p: &Path| {
        reading(p);
        disk_usage_ticking(p, stop, &mut |q| reading(q))
    };

    let categories: Vec<_> = CATEGORIES.iter().filter(|c| full_access || !c.guarded).collect();
    // Then Docker, installers and projects.
    let steps = categories.len().saturating_add(3);
    for (done, category) in categories.iter().enumerate() {
        send(Event::Step(done, steps));
        for target in catalog::targets(category, home) {
            if stop() {
                return;
            }
            match category.shape {
                Shape::Contents => {
                    let size = size_of(&target);
                    if size > 0 {
                        let name = if category.paths.len() > 1 {
                            format!("{}: {}", category.name, leaf(&target))
                        } else {
                            category.name.to_owned()
                        };
                        send(Event::Found(on_disk(
                            category.group,
                            name,
                            &target,
                            size,
                            category.risk,
                            Removal::Contents,
                        )));
                    }
                }
                Shape::Children => {
                    for child in catalog::children(&target) {
                        if stop() {
                            return;
                        }
                        let size = size_of(&child);
                        if size >= WORTH_LISTING {
                            let name = format!("{}: {}", category.name, leaf(&child));
                            send(Event::Found(on_disk(
                                category.group,
                                name,
                                &child,
                                size,
                                category.risk,
                                Removal::Whole,
                            )));
                        }
                    }
                }
            }
        }
    }

    if stop() {
        return;
    }
    send(Event::Step(steps.saturating_sub(3), steps));
    if let Some(bin) = docker::binary(home) {
        reading(&bin);
        let image = |id: String, name: String, size: u64, removal: Removal| Item {
            id: id.clone(),
            group: DOCKER,
            name,
            path: id.into(),
            size,
            risk: Risk::Review,
            removal,
        };
        // A daemon that is not running has nothing to offer.
        for i in docker::unused_images(&bin).unwrap_or_default() {
            let name = format!("Image: {}", i.name);
            send(Event::Found(image(
                i.id.clone(),
                name,
                i.size,
                Removal::DockerImage(i.id),
            )));
        }
        let cached = docker::build_cache(&bin);
        if cached > 0 {
            send(Event::Found(image(
                "docker build cache".to_owned(),
                "Build cache".to_owned(),
                cached,
                Removal::DockerCache,
            )));
        }
    }

    send(Event::Step(steps.saturating_sub(2), steps));
    if full_access {
        for dir in ["Downloads", "Desktop"] {
            let Ok(entries) = fs::read_dir(home.join(dir)) else {
                continue;
            };
            for path in entries.flatten().map(|e| e.path()) {
                let installer = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| INSTALLER_EXTENSIONS.iter().any(|k| e.eq_ignore_ascii_case(k)));
                if installer && fs::symlink_metadata(&path).is_ok_and(|m| m.is_file() && !platform::is_link(&m)) {
                    let size = size_of(&path);
                    send(Event::Found(on_disk(
                        INSTALLERS,
                        leaf(&path),
                        &path,
                        size,
                        Risk::Review,
                        Removal::Whole,
                    )));
                }
            }
        }
    }

    send(Event::Step(steps.saturating_sub(1), steps));
    let skip: &[&str] = if root == home && !full_access { GUARDED } else { &[] };
    let mut found = |path: std::path::PathBuf, kind: artifacts::Kind| {
        let size = size_of(&path);
        let project = path.parent().map_or_else(String::new, leaf);
        let name = format!("{project}: {}", kind.label());
        send(Event::Found(on_disk(
            PROJECTS,
            name,
            &path,
            size,
            Risk::Review,
            Removal::Whole,
        )));
    };
    if deep {
        artifacts::find_deep(root, skip, stop, &mut found);
    } else {
        artifacts::find(root, ARTIFACT_DEPTH, skip, stop, &mut found);
    }
}

/// Bytes allocated on disk under `path` (blocks, as `du` counts them, not file lengths), not following symlinks.
/// Hard-linked entries count once per walk. Unreadable entries count as zero.
/// When cancelled, the function returns the allocation counted so far.
pub fn disk_usage(path: &Path, stop: &dyn Fn() -> bool) -> u64 {
    disk_usage_ticking(path, stop, &mut |_| {})
}

/// [`disk_usage`], calling `tick` with the path being read every 256 entries, so a caller can show the walk moving.
pub fn disk_usage_ticking(path: &Path, stop: &dyn Fn() -> bool, tick: &mut dyn FnMut(&Path)) -> u64 {
    walk_usage(path, stop, tick, true)
}

fn walk_usage(path: &Path, stop: &dyn Fn() -> bool, tick: &mut dyn FnMut(&Path), use_bulk: bool) -> u64 {
    let Ok(root_metadata) = fs::symlink_metadata(path) else {
        return 0;
    };
    let volume = platform::device(&root_metadata);
    let mut total = 0_u64;
    let mut links = HashSet::new();
    let mut seen = 0_u32;
    let mut entry_seen = |path: &Path| {
        seen = seen.wrapping_add(1);
        if seen % 256 == 0 {
            tick(path);
        }
    };
    #[cfg(target_os = "macos")]
    let mut buffer = use_bulk.then(bulk::Buffer::new);
    #[cfg(not(target_os = "macos"))]
    let _ = use_bulk;

    let mut pending = vec![path.to_path_buf()];
    let mut root_metadata = Some(root_metadata);
    while let Some(next) = pending.pop() {
        if stop() {
            break;
        }
        entry_seen(&next);
        let Ok(meta) = root_metadata.take().map_or_else(|| fs::symlink_metadata(&next), Ok) else {
            continue;
        };
        if platform::device(&meta) != volume {
            continue;
        }
        #[cfg(unix)]
        if meta.is_dir() || meta.nlink() <= 1 || links.insert(meta.ino()) {
            total = total.saturating_add(meta.blocks().saturating_mul(512));
        }
        #[cfg(windows)]
        if meta.is_file()
            && !platform::is_link(&meta)
            && let Some((bytes, id)) = platform::windows::allocation(&next)
            && id.is_none_or(|id| links.insert(id))
        {
            total = total.saturating_add(bytes);
        }
        if platform::can_descend(&meta) {
            #[cfg(target_os = "macos")]
            if let Some(bytes) = buffer
                .as_mut()
                .and_then(|buf| buf.read(&next, volume, &mut pending, stop, &mut entry_seen))
            {
                total = total.saturating_add(bytes);
                continue;
            }
            if let Ok(entries) = fs::read_dir(&next) {
                for entry in entries {
                    if stop() {
                        break;
                    }
                    if let Ok(entry) = entry {
                        pending.push(entry.path());
                    }
                }
            }
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_and_hard_link_allocation() {
        let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/target/test-tmp")).join("scan-links");
        fs::remove_dir_all(&root).ok();
        fs::create_dir_all(&root).unwrap();
        let file = root.join("file");
        fs::write(&file, vec![1_u8; 128 * 1024]).unwrap();
        let before = disk_usage(&root, &|| false);
        fs::hard_link(&file, root.join("second-name")).unwrap();
        assert!(before >= 128 * 1024);
        assert_eq!(disk_usage(&root, &|| false), before);
        let (total, free) = volume(&root).unwrap();
        assert!(total >= before && total >= free);
    }

    #[test]
    #[cfg(unix)]
    fn counts_nested_files_and_follows_no_symlink() {
        let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/target/test-tmp")).join("scan-nested");
        fs::remove_dir_all(&root).ok();
        fs::create_dir_all(root.join("a/b")).unwrap();
        fs::write(root.join("a/b/file"), vec![1_u8; 100_000]).unwrap();
        let outside = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/target/test-tmp")).join("scan-outside");
        fs::remove_dir_all(&outside).ok();
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("big"), vec![1_u8; 1_000_000]).unwrap();
        std::os::unix::fs::symlink(&outside, root.join("link")).unwrap();
        let size = disk_usage(&root, &|| false);
        assert!(size >= 100_000, "{size}");
        assert!(size < 500_000, "the symlink target was counted: {size}");
        assert_eq!(disk_usage(&root, &|| true), 0, "stopped at once");
    }
    #[test]
    #[cfg(target_os = "macos")]
    fn bulk_matches_portable_walk_for_mixed_entries() {
        use std::os::unix::fs::PermissionsExt;

        let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/target/test-tmp")).join("scan-bulk");
        fs::create_dir_all(&root).unwrap();
        let denied = root.join("denied");
        if denied.exists() {
            fs::set_permissions(&denied, fs::Permissions::from_mode(0o700)).unwrap();
        }
        fs::remove_dir_all(&root).unwrap();
        fs::create_dir_all(root.join("nested")).unwrap();
        fs::create_dir(&denied).unwrap();

        let name = "dữ-liệu";
        fs::create_dir(root.join(name)).unwrap();
        fs::write(root.join(name).join("file"), vec![2_u8; 8192]).unwrap();
        fs::write(root.join("file"), vec![1_u8; 8192]).unwrap();
        fs::write(root.join("file/..namedfork/rsrc"), vec![3_u8; 8192]).unwrap();
        fs::write(root.join("nested/shared"), vec![1_u8; 32768]).unwrap();
        fs::hard_link(root.join("nested/shared"), root.join("second-link")).unwrap();
        fs::File::create(root.join("sparse"))
            .unwrap()
            .set_len(64 * 1024 * 1024)
            .unwrap();
        std::os::unix::fs::symlink("nested", root.join("link")).unwrap();
        fs::write(denied.join("file"), vec![3_u8; 65536]).unwrap();
        fs::set_permissions(&denied, fs::Permissions::from_mode(0)).unwrap();

        let metadata = fs::symlink_metadata(&root).unwrap();
        let mut pending = Vec::new();
        let direct = bulk::Buffer::new().read(&root, metadata.dev(), &mut pending, &|| false, &mut |_| {});
        let fast = walk_usage(&root, &|| false, &mut |_| {}, true);
        let portable = walk_usage(&root, &|| false, &mut |_| {}, false);
        fs::remove_file(root.join("second-link")).unwrap();
        let without_second_link = disk_usage(&root, &|| false);
        fs::set_permissions(&denied, fs::Permissions::from_mode(0o700)).unwrap();

        assert_eq!(direct, Some(fs::metadata(root.join("file")).unwrap().blocks() * 512));
        assert!(pending.contains(&root.join(name)));
        assert!(pending.contains(&root.join("second-link")));
        assert_eq!(fast, portable);
        assert_eq!(portable, without_second_link);
    }
}
