//! Darwin directory enumeration with packed attributes from <sys/attr.h>.

use std::ffi::{OsStr, c_int, c_void};
use std::fs::OpenOptions;
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

const ATTR_CMN_NAME: u32 = 0x0000_0001;
const ATTR_CMN_OBJTYPE: u32 = 0x0000_0008;
const ATTR_CMN_ERROR: u32 = 0x2000_0000;
const ATTR_CMN_RETURNED_ATTRS: u32 = 0x8000_0000;
const ATTR_FILE_LINKCOUNT: u32 = 0x0000_0001;
const ATTR_FILE_ALLOCSIZE: u32 = 0x0000_0004;
const FSOPT_PACK_INVAL_ATTRS: u64 = 0x0000_0008;
const FILE_ATTRS: u32 = ATTR_FILE_LINKCOUNT | ATTR_FILE_ALLOCSIZE;
const VREG: u32 = 1;
const O_DIRECTORY: c_int = 0x0010_0000;
const O_NOFOLLOW: c_int = 0x0000_0100;

#[repr(C)]
struct AttrList {
    bitmap_count: u16,
    reserved: u16,
    common: u32,
    volume: u32,
    directory: u32,
    file: u32,
    fork: u32,
}

unsafe extern "C" {
    fn getattrlistbulk(fd: c_int, attrs: *mut AttrList, buffer: *mut c_void, len: usize, options: u64) -> c_int;
}

#[repr(align(8))]
pub(super) struct Buffer([u8; 32 * 1024]);

impl Buffer {
    pub(super) fn new() -> Self {
        Self([0; 32 * 1024])
    }

    /// Sum ordinary files directly, leaving other entries for the portable walk.
    /// An error rolls back the directory so the caller can enumerate it again.
    pub(super) fn read(
        &mut self,
        dir: &Path,
        volume: u64,
        pending: &mut Vec<PathBuf>,
        stop: &dyn Fn() -> bool,
        entry_seen: &mut dyn FnMut(&Path),
    ) -> Option<u64> {
        let fd = OpenOptions::new()
            .read(true)
            .custom_flags(O_DIRECTORY | O_NOFOLLOW)
            .open(dir)
            .ok()?;
        if fd.metadata().ok()?.dev() != volume {
            return None;
        }
        let start = pending.len();
        let result = self.read_entries(&fd, dir, pending, stop, entry_seen);
        if result.is_none() {
            pending.truncate(start);
        }
        result
    }

    fn read_entries(
        &mut self,
        fd: &std::fs::File,
        dir: &Path,
        pending: &mut Vec<PathBuf>,
        stop: &dyn Fn() -> bool,
        entry_seen: &mut dyn FnMut(&Path),
    ) -> Option<u64> {
        let mut attrs = AttrList {
            bitmap_count: 5,
            reserved: 0,
            common: ATTR_CMN_NAME | ATTR_CMN_OBJTYPE | ATTR_CMN_RETURNED_ATTRS | ATTR_CMN_ERROR,
            volume: 0,
            directory: 0,
            file: FILE_ATTRS,
            fork: 0,
        };
        let mut total = 0_u64;
        while !stop() {
            // The fd is live, attrs matches Darwin's attrlist, and the buffer is writable and aligned.
            let count = unsafe {
                getattrlistbulk(
                    fd.as_raw_fd(),
                    &mut attrs,
                    self.0.as_mut_ptr().cast(),
                    self.0.len(),
                    FSOPT_PACK_INVAL_ATTRS,
                )
            };
            if count < 0 {
                return None;
            }
            if count == 0 {
                break;
            }

            let mut records = self.0.as_slice();
            for _ in 0..count {
                let len = word(records, 0)? as usize;
                let (record, rest) = records.split_at_checked(len)?;
                records = rest;
                // Length, five returned-attribute masks, error, name reference, object type,
                // file link count, and allocated size, in Darwin's packed order.
                let common = word(record, 4)?;
                let file = word(record, 16)?;
                if common & ATTR_CMN_NAME == 0 {
                    return None;
                }
                if word(record, 24)? == 0
                    && common & ATTR_CMN_OBJTYPE != 0
                    && word(record, 36)? == VREG
                    && file & FILE_ATTRS == FILE_ATTRS
                    && word(record, 40)? == 1
                {
                    let allocated = i64::from_ne_bytes(record.get(44..52)?.try_into().ok()?);
                    total = total.saturating_add(u64::try_from(allocated).ok()?);
                    entry_seen(dir);
                } else {
                    let offset = i32::from_ne_bytes(record.get(28..32)?.try_into().ok()?);
                    let name_start = usize::try_from(28_i64 + i64::from(offset)).ok()?;
                    let name_end = name_start.checked_add(word(record, 32)? as usize)?;
                    let name = record.get(name_start..name_end)?.strip_suffix(&[0])?;
                    if name.is_empty() || name.contains(&b'/') || name.contains(&0) || name == b"." || name == b".." {
                        return None;
                    }
                    pending.push(dir.join(OsStr::from_bytes(name)));
                }
            }
        }
        Some(total)
    }
}

fn word(record: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_ne_bytes(record.get(offset..offset + 4)?.try_into().ok()?))
}
