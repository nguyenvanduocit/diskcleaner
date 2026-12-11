//! Project directories that a build recreates: `node_modules`, and Cargo's `target` beside a `Cargo.toml`.

use crate::platform;
use std::fs;
use std::path::{Path, PathBuf};

/// What kind of artifact a directory is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    NodeModules,
    CargoTarget,
    NextBuild,
    SwiftBuild,
}

impl Kind {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::NodeModules => "node_modules",
            Self::CargoTarget => "Cargo target",
            Self::SwiftBuild => "SwiftPM build",
            Self::NextBuild => "Next.js build",
        }
    }
}

/// Directories under `root`, at most `depth` levels down, that are artifacts. A match is not entered (its inside is
/// not a project), and neither are hidden directories, `Library`, nor the direct children of `root` named in `skip`; a
/// symlink is never followed, nor another volume mounted under `root` entered (`~/OrbStack` hangs an `open`).
/// `found` hears each
/// match as the walk goes; `stop` is asked between directories.
pub fn find(root: &Path, depth: usize, skip: &[&str], stop: &dyn Fn() -> bool, found: &mut dyn FnMut(PathBuf, Kind)) {
    walk(root, Some(depth), skip, stop, found);
}

/// Search an explicitly selected workspace without a depth limit.
pub fn find_deep(root: &Path, skip: &[&str], stop: &dyn Fn() -> bool, found: &mut dyn FnMut(PathBuf, Kind)) {
    walk(root, None, skip, stop, found);
}

fn next_project(dir: &Path) -> bool {
    if ["next.config.js", "next.config.mjs", "next.config.ts"].iter().any(|name| dir.join(name).is_file()) {
        return true;
    }
    let manifest = dir.join("package.json");
    if !fs::symlink_metadata(&manifest).is_ok_and(|m| m.is_file() && m.len() <= 2 * 1024 * 1024) {
        return false;
    }
    fs::read(manifest).ok()
        .and_then(|data| serde_json::from_slice::<serde_json::Value>(&data).ok())
        .is_some_and(|json| ["dependencies", "devDependencies"].iter().any(|key| json[*key]["next"].is_string()))
}

fn walk(
    root: &Path,
    depth: Option<usize>,
    skip: &[&str],
    stop: &dyn Fn() -> bool,
    found: &mut dyn FnMut(PathBuf, Kind),
) {
    let Ok(metadata) = fs::symlink_metadata(root) else {
        return;
    };
    if !platform::can_descend(&metadata) {
        return;
    }
    let volume = platform::device(&metadata);
    let mut pending = vec![(root.to_path_buf(), 0_usize)];
    while let Some((dir, level)) = pending.pop() {
        if stop() {
            return;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            if stop() {
                return;
            }
            if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                continue;
            }
            let name = entry.file_name();
            let name = name.as_encoded_bytes();
            let artifact = match name {
                b"node_modules" => Some(Kind::NodeModules),
                b"target" if dir.join("Cargo.toml").is_file() => Some(Kind::CargoTarget),
                b".build" if dir.join("Package.swift").is_file() => Some(Kind::SwiftBuild),
                b".next" if next_project(&dir) => Some(Kind::NextBuild),
                _ => None,
            };
            let descend = artifact.is_none()
                && !name.starts_with(b".")
                && name != b"Library"
                && !(cfg!(windows) && name.eq_ignore_ascii_case(b"AppData"))
                && !(level == 0 && skip.iter().any(|skip| name == skip.as_bytes()))
                && depth.is_none_or(|limit| level < limit);
            if (artifact.is_some() || descend)
                && entry
                    .metadata()
                    .is_ok_and(|m| platform::can_descend(&m) && platform::device(&m) == volume)
            {
                let path = entry.path();
                if let Some(kind) = artifact {
                    found(path, kind);
                } else {
                    pending.push((path, level.saturating_add(1)));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn collect(root: &Path, depth: usize) -> Vec<(PathBuf, Kind)> {
        let mut out = Vec::new();
        find(root, depth, &["Documents"], &|| false, &mut |p, k| out.push((p, k)));
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    #[test]
    fn finds_artifacts_and_leaves_lookalikes() {
        let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/target/test-tmp")).join("artifacts");
        fs::remove_dir_all(&root).ok();
        for dir in [
            "web/node_modules/dep/node_modules",
            "rs/target/debug",
            "plain/target",
            ".hidden/node_modules",
            "deep/a/b/c/node_modules",
            "Documents/app/node_modules",
        ] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        fs::write(root.join("rs/Cargo.toml"), "").unwrap();
        let got = collect(&root, 3);
        assert_eq!(
            got,
            vec![
                (root.join("rs/target"), Kind::CargoTarget),
                (root.join("web/node_modules"), Kind::NodeModules),
            ],
            "`target` needs a Cargo.toml, a match is not entered, hidden and too deep are skipped"
        );
        assert_eq!(collect(&root, 4).len(), 3, "a deeper walk reaches deep/a/b/c");
    }
    #[test]
    fn recognizes_manifest_backed_project_outputs() {
        let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/target/test-tmp/artifact-manifests"));
        fs::create_dir_all(root.join("swift/.build")).unwrap();
        fs::create_dir_all(root.join("web/.next")).unwrap();
        fs::create_dir_all(root.join("plain/.build")).unwrap();
        fs::create_dir_all(root.join("plain/.next")).unwrap();
        fs::write(root.join("swift/Package.swift"), "").unwrap();
        fs::write(root.join("web/package.json"), r#"{"devDependencies":{"next":"15"}}"#).unwrap();
        assert_eq!(collect(root, 5), vec![(root.join("swift/.build"), Kind::SwiftBuild), (root.join("web/.next"), Kind::NextBuild)]);
    }
    #[test]
    fn deep_finds_nested_projects_and_checks_next_config() {
        let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/target/test-tmp")).join("artifacts-deep");
        fs::remove_dir_all(&root).ok();
        let project = root.join(".workspace/one/two/three/four/five/six/app");
        for dir in [
            project.join(".next"),
            project.join("fake/.next"),
            project.join(".git/ignored/node_modules"),
            project.join("node_modules/dep/node_modules"),
        ] {
            fs::create_dir_all(dir).unwrap();
        }
        fs::write(project.join("next.config.mjs"), "").unwrap();

        let workspace = root.join(".workspace");
        assert!(collect(&workspace, 5).is_empty());
        let mut got = Vec::new();
        find_deep(&workspace, &[], &|| false, &mut |path, kind| got.push((path, kind)));
        got.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(
            got,
            [
                (project.join(".next"), Kind::NextBuild),
                (project.join("node_modules"), Kind::NodeModules)
            ]
        );
    }
}
