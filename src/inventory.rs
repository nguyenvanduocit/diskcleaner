//! A compact index for the overview and file review pages, built alongside the directory tree.
use crate::{explore, platform};
use std::{
    collections::{BTreeMap, HashMap, hash_map::DefaultHasher},
    fs::{self, File},
    hash::Hasher,
    io::{self, BufRead, BufReader, Read},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime},
};

pub const NAMES: [&str; 6] = ["Videos", "Apps", "Other", "Documents", "Photos", "Games"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub path: PathBuf,
    pub bytes: u64,
    pub len: u64,
    pub modified: Option<SystemTime>,
    pub kind: usize,
}

#[derive(Default)]
pub struct Inventory {
    pub files: Vec<Arc<Record>>,
    pub sizes: [u64; 6],
    pub parts: [Vec<u64>; 6],
    pub folders: Vec<(PathBuf, u64)>,
    pub types: Vec<(String, u64)>,
    pub root: PathBuf,
    pub skipped: usize,
}

fn kind(path: &Path, ext: &str) -> usize {
    if path.components().any(|p| {
        p.as_os_str().eq_ignore_ascii_case("steamapps")
            || p.as_os_str().eq_ignore_ascii_case("Games")
    }) {
        return 5;
    }
    if path
        .ancestors()
        .any(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("app")))
    {
        return 1;
    }
    match ext {
        "mp4" | "mov" | "avi" | "mkv" | "webm" | "m4v" => 0,
        "exe" | "msi" | "appimage" | "apk" => 1,
        "jpg" | "jpeg" | "png" | "heic" | "heif" | "webp" | "tiff" | "gif" | "raw" | "dng" => 4,
        "pdf" | "doc" | "docx" | "txt" | "md" | "csv" | "xlsx" | "pptx" | "pages" | "odt" => 3,
        _ => 2,
    }
}

#[cfg(test)]
pub fn scan(
    root: &Path,
    home: &Path,
    full: bool,
    stop: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(&Path, u64),
) -> io::Result<(explore::Entry, Inventory)> {
    scan_observing(root, home, full, stop, progress, &mut |_| {})
}

pub(crate) fn scan_observing(
    root: &Path,
    home: &Path,
    full: bool,
    stop: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(&Path, u64),
    found: &mut dyn FnMut(&Arc<Record>),
) -> io::Result<(explore::Entry, Inventory)> {
    let mut index = Inventory {
        root: root.to_owned(),
        ..Inventory::default()
    };
    let mut types = BTreeMap::<String, u64>::new();
    let blocked: Vec<_> = if cfg!(target_os = "macos") && !full {
        [
            "Desktop",
            "Documents",
            "Downloads",
            "Music",
            "Movies",
            "Pictures",
            "Library/Mail",
            "Library/Messages",
            "Library/Safari",
            "Library/Containers",
            "Library/Group Containers",
        ]
        .iter()
        .map(|p| home.join(p))
        .collect()
    } else {
        vec![]
    };
    let tree = explore::index_observing(
        root,
        stop,
        progress,
        &mut |p, m, bytes| {
            let ext = p
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let k = kind(p, &ext);
            index.sizes[k] = index.sizes[k].saturating_add(bytes);
            let sum = types.entry(ext).or_default();
            *sum = sum.saturating_add(bytes);
            let record = Arc::new(Record {
                path: p.to_owned(),
                bytes,
                len: m.len(),
                modified: m.modified().ok(),
                kind: k,
            });
            found(&record);
            index.files.push(record);
        },
        &|p| !blocked.iter().any(|b| p == b),
    )?;
    index
        .files
        .sort_unstable_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.path.cmp(&b.path)));
    for f in &index.files {
        let parts = &mut index.parts[f.kind];
        if parts.len() < 16 {
            parts.push(f.bytes);
        } else {
            parts[15] = parts[15].saturating_add(f.bytes);
        }
    }
    index.folders = tree
        .children
        .iter()
        .filter(|n| n.directory)
        .map(|n| (root.join(&n.name), n.bytes))
        .collect();
    index.types = types.into_iter().collect();
    index.types.sort_by_key(|t| std::cmp::Reverse(t.1));
    index.skipped = tree.skipped;
    Ok((tree, index))
}

pub fn old(f: &Record) -> bool {
    f.modified
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|age| age >= Duration::from_secs(365 * 86400))
}

fn open_regular(path: &Path) -> io::Result<File> {
    let m = fs::symlink_metadata(path)?;
    if !m.is_file() || platform::is_link(&m) {
        return Err(io::Error::other("File type changed"));
    }
    File::open(path)
}

pub fn equal(a: &Path, b: &Path, stop: &dyn Fn() -> bool) -> io::Result<bool> {
    let mut a = BufReader::with_capacity(65536, open_regular(a)?);
    let mut b = BufReader::with_capacity(65536, open_regular(b)?);
    loop {
        if stop() {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "Stopped"));
        }
        let x = a.fill_buf()?;
        let y = b.fill_buf()?;
        if x.is_empty() || y.is_empty() {
            return Ok(x.is_empty() && y.is_empty());
        }
        let n = x.len().min(y.len());
        if x[..n] != y[..n] {
            return Ok(false);
        }
        a.consume(n);
        b.consume(n);
    }
}

pub fn duplicates(files: &[Arc<Record>], stop: &dyn Fn() -> bool) -> BTreeMap<PathBuf, PathBuf> {
    let mut counts = HashMap::<u64, usize>::new();
    for f in files.iter().filter(|f| f.bytes > 0) {
        *counts.entry(f.len).or_default() += 1;
    }
    let mut seen = HashMap::<(u64, u64), Vec<&Path>>::new();
    let mut copies = BTreeMap::new();
    let mut buf = [0u8; 65536];
    for f in files
        .iter()
        .filter(|f| f.len > 0 && f.bytes > 0 && counts.get(&f.len).copied().unwrap_or(0) > 1)
    {
        if stop() {
            break;
        }
        let Ok(mut reader) = open_regular(&f.path) else {
            continue;
        };
        let mut hash = DefaultHasher::new();
        let ok = loop {
            if stop() {
                return copies;
            }
            match reader.read(&mut buf) {
                Ok(0) => break true,
                Ok(n) => hash.write(&buf[..n]),
                Err(_) => break false,
            }
        };
        if !ok {
            continue;
        }
        let originals = seen.entry((f.len, hash.finish())).or_default();
        if let Some(keep) = originals
            .iter()
            .find(|p| equal(p, &f.path, stop).unwrap_or(false))
        {
            copies.insert(f.path.clone(), keep.to_path_buf());
        } else {
            originals.push(&f.path);
        }
    }
    copies
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn classifies_and_verifies_duplicates_before_cleanup() {
        let root = Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/target/test-tmp/scout-inventory"
        ));
        for sub in ["Downloads", "Photos"] {
            fs::create_dir_all(root.join(sub)).unwrap();
        }
        let a = root.join("Photos/a.jpg");
        let b = root.join("Downloads/b.jpg");
        let other = root.join("Downloads/c.jpg");
        for (p, value) in [(&a, 1), (&b, 1), (&other, 2)] {
            fs::write(p, vec![value; 15000]).unwrap();
        }
        let (_, index) = scan(root, root, true, &|| false, &mut |_, _| {}).unwrap();
        let copies = duplicates(&index.files, &|| false);
        assert_eq!(copies.len(), 1);
        let (p, keep) = copies.first_key_value().unwrap();
        assert_ne!(p, keep);
        assert!(index.files.iter().all(|f| f.kind == 4));
        let record = index.files.iter().find(|r| &r.path == p).unwrap();
        let item = crate::Item {
            id: p.display().to_string(),
            name: "duplicate".into(),
            group: "Reviewed files",
            path: p.clone(),
            size: record.bytes,
            risk: crate::Risk::Review,
            removal: crate::Removal::ReviewedFile {
                len: record.len,
                modified: record.modified.unwrap(),
                keep: Some(keep.clone()),
            },
        };
        fs::write(keep, vec![3; 15000]).unwrap();
        assert!(!crate::clean::remove(&item, root).failed.is_empty());
        assert!(p.exists());
    }
}
