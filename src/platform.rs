//! Filesystem differences shared by discovery and cleanup.

use std::fs::Metadata;

#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
#[cfg(windows)]
use std::os::windows::fs::MetadataExt;

#[cfg(windows)]
#[path = "platform/windows.rs"]
pub(crate) mod windows;

pub(crate) fn is_link(meta: &Metadata) -> bool {
    #[cfg(unix)]
    return meta.is_symlink();
    #[cfg(windows)]
    return meta.file_attributes() & windows::REPARSE_POINT != 0;
}

pub(crate) fn can_descend(meta: &Metadata) -> bool {
    meta.is_dir() && !is_link(meta)
}

pub(crate) fn device(meta: &Metadata) -> u64 {
    #[cfg(unix)]
    return meta.dev();
    // Windows mounts and junctions are reparse points, excluded by can_descend.
    #[cfg(windows)]
    {
        let _ = meta;
        0
    }
}
