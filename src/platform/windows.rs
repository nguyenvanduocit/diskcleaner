//! Win32 volume and allocation queries.

use std::ffi::c_void;
use std::fs::OpenOptions;
use std::mem::{MaybeUninit, size_of};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::Path;

pub(crate) const REPARSE_POINT: u32 = 0x0400;
const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
const READ_ATTRIBUTES: u32 = 0x0080;
const FILE_STANDARD_INFO_CLASS: i32 = 1;
const FILE_ID_INFO_CLASS: i32 = 18;

#[repr(C)]
struct FileStandardInfo {
    allocation_size: i64,
    end_of_file: i64,
    links: u32,
    delete_pending: u8,
    directory: u8,
}

#[derive(Eq, Hash, PartialEq)]
#[repr(C)]
pub(crate) struct FileIdInfo {
    volume_serial: u64,
    identifier: [u8; 16],
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetDiskFreeSpaceExW(path: *const u16, caller_free: *mut u64, total: *mut u64, free: *mut u64) -> i32;
    fn GetFileInformationByHandleEx(handle: *mut c_void, class: i32, info: *mut c_void, length: u32) -> i32;
}

pub(crate) fn volume(path: &Path) -> Option<(u64, u64)> {
    let path = path.canonicalize().ok()?;
    let wide_path: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    let (mut free, mut total) = (0, 0);
    // The path is NUL terminated and both output pointers remain valid for the call.
    let result = unsafe { GetDiskFreeSpaceExW(wide_path.as_ptr(), &mut free, &mut total, std::ptr::null_mut()) };
    (result != 0).then_some((total, free))
}

pub(crate) fn allocation(path: &Path) -> Option<(u64, Option<FileIdInfo>)> {
    let file = OpenOptions::new()
        .access_mode(READ_ATTRIBUTES)
        .custom_flags(OPEN_REPARSE_POINT)
        .open(path)
        .ok()?;
    if super::is_link(&file.metadata().ok()?) {
        return None;
    }
    let mut info = MaybeUninit::<FileStandardInfo>::uninit();
    // The handle is live and the buffer has the layout required by FileStandardInfo.
    let result = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FILE_STANDARD_INFO_CLASS,
            info.as_mut_ptr().cast(),
            size_of::<FileStandardInfo>() as u32,
        )
    };
    if result == 0 {
        return None;
    }
    // On success the API filled the requested structure.
    let info = unsafe { info.assume_init() };
    let size = u64::try_from(info.allocation_size).ok()?;
    if info.links <= 1 {
        return Some((size, None));
    }
    let mut id = MaybeUninit::<FileIdInfo>::uninit();
    // FileIdInfo includes the volume serial and the filesystem's 128-bit file ID.
    let result = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FILE_ID_INFO_CLASS,
            id.as_mut_ptr().cast(),
            size_of::<FileIdInfo>() as u32,
        )
    };
    if result == 0 {
        return None;
    }
    // On success the API filled the ID and volume serial.
    Some((size, Some(unsafe { id.assume_init() })))
}
