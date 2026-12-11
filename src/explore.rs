//! Read-only allocation index for one filesystem. A hard link is attributed to its first encountered name.
use crate::platform;
#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
use std::{collections::HashSet, ffi::OsString, fs, io, path::Path};

#[derive(Default, PartialEq)]
pub(crate) struct Entry {
    pub name: OsString,
    pub bytes: u64,
    pub skipped: usize,
    pub directory: bool,
    pub children: Vec<Entry>,
}

#[cfg(test)]
pub(crate) fn index(
    root: &Path,
    stop: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(&Path, u64),
) -> io::Result<Entry> {
    index_observing(root, stop, progress, &mut |_, _, _| {}, &|_| true)
}

pub(crate) fn index_observing(
    root: &Path,
    stop: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(&Path, u64),
    file: &mut dyn FnMut(&Path, &fs::Metadata, u64),
    can_read: &dyn Fn(&Path) -> bool,
) -> io::Result<Entry> {
    let metadata = fs::symlink_metadata(root)?;
    if !platform::can_descend(&metadata) {
        return Err(io::Error::other("Choose a directory"));
    }
    let device = platform::device(&metadata);
    let mut links = HashSet::new();
    let mut allocation = |_path: &Path, meta: &fs::Metadata| -> Option<u64> {
        #[cfg(unix)]
        return Some(
            if meta.is_dir() || meta.nlink() <= 1 || links.insert(meta.ino()) {
                meta.blocks().saturating_mul(512)
            } else {
                0
            },
        );
        #[cfg(windows)]
        {
            if !meta.is_file() || platform::is_link(meta) {
                return Some(0);
            }
            let (size, id) = platform::windows::allocation(_path)?;
            Some(if id.is_none_or(|id| links.insert(id)) {
                size
            } else {
                0
            })
        }
    };
    let root_entry = Entry {
        directory: true,
        bytes: allocation(root, &metadata).unwrap_or(0),
        ..Entry::default()
    };
    // Store relative names in the index. Only the current branch needs full paths.
    let mut stack = vec![(fs::read_dir(root)?, root_entry)];
    let mut path = root.to_owned();
    let mut measured = 0u64;
    let mut count = 0usize;
    while let Some((entries, parent)) = stack.last_mut() {
        if stop() {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "Scan stopped"));
        }
        let entry = match entries.next() {
            Some(Ok(e)) => e,
            Some(Err(_)) => {
                parent.skipped += 1;
                continue;
            }
            None => {
                let (_, mut done) = stack.pop().unwrap();
                done.children.sort_unstable_by(|a, b| {
                    b.bytes.cmp(&a.bytes).then_with(|| a.name.cmp(&b.name))
                });
                if let Some((_, parent)) = stack.last_mut() {
                    parent.bytes = parent.bytes.saturating_add(done.bytes);
                    parent.skipped += done.skipped;
                    parent.children.push(done);
                    path.pop();
                    continue;
                }
                return Ok(done);
            }
        };
        path.push(entry.file_name());
        let mut node = Entry {
            name: entry.file_name(),
            ..Entry::default()
        };
        if !can_read(&path) {
            parent.skipped += 1;
            path.pop();
            continue;
        }
        if let Ok(meta) = fs::symlink_metadata(&path) {
            if platform::device(&meta) != device {
                path.pop();
                continue;
            }
            node.directory = platform::can_descend(&meta);
            match allocation(&path, &meta) {
                Some(size) => node.bytes = size,
                None => node.skipped += 1,
            }
            if meta.is_file() && !platform::is_link(&meta) {
                file(&path, &meta, node.bytes);
            }
            measured = measured.saturating_add(node.bytes);
            count += 1;
            if count % 256 == 0 {
                progress(&path, measured);
            }
            if node.directory {
                match fs::read_dir(&path) {
                    Ok(children) => {
                        stack.push((children, node));
                        continue;
                    }
                    Err(_) => node.skipped += 1,
                }
            }
        } else {
            node.skipped += 1;
        }
        parent.bytes = parent.bytes.saturating_add(node.bytes);
        parent.skipped += node.skipped;
        parent.children.push(node);
        path.pop();
    }
    unreachable!()
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    #[test]
    fn includes_unknown_and_hidden_data_and_counts_shared_blocks_once() {
        let root = Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/target/test-tmp/explore-index"
        ));
        fs::remove_dir_all(root).ok();
        fs::create_dir_all(root.join(".private")).unwrap();
        fs::write(root.join(".private/export"), vec![23; 131072]).unwrap();
        fs::hard_link(root.join(".private/export"), root.join("other")).unwrap();
        std::os::unix::fs::symlink(root, root.join("loop")).unwrap();
        let tree = index(root, &|| false, &mut |_, _| {}).unwrap();
        assert_eq!(tree.bytes, crate::scan::disk_usage(root, &|| false));
        assert_eq!(tree.children.len(), 3);
        assert_eq!(tree.skipped, 0);
        assert!(index(root, &|| true, &mut |_, _| {}).is_err());
    }
}
