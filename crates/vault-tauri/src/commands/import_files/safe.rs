//! The file-system half of the coding-tools reader (ADR-SEC-059 items 2-3):
//! which entries may be listed or opened, and the open that follows no link
//! and waits on no FIFO. The pure decisions live in [`super::checks`].

use std::fs::{File, Metadata, OpenOptions};
use std::io;
use std::path::Path;

use super::checks;
use super::codes::Refused;

/// A folder that may be listed: not a link, not online-only, a folder.
pub(super) fn check_dir(meta: &Metadata) -> Result<(), Refused> {
    if meta.file_type().is_symlink() {
        return Err(Refused::Link);
    }
    if cloud_only(meta) {
        return Err(Refused::CloudOnly);
    }
    if !meta.is_dir() {
        return Err(Refused::NotRegular);
    }
    Ok(())
}

/// A file that may be opened: not a link, not online-only, a regular file
/// (no FIFO, socket or device).
pub(super) fn check_file(meta: &Metadata) -> Result<(), Refused> {
    if meta.file_type().is_symlink() {
        return Err(Refused::Link);
    }
    if cloud_only(meta) {
        return Err(Refused::CloudOnly);
    }
    if !meta.is_file() {
        return Err(Refused::NotRegular);
    }
    // A second name for the same file can sit anywhere on the disk, so a
    // hard-linked file is not known to belong to the tool's folder.
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.nlink() > 1 {
            return Err(Refused::HardLink);
        }
    }
    Ok(())
}

/// Whether the entry is an online-only cloud placeholder.
fn cloud_only(meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        checks::windows_cloud_only(meta.file_attributes())
    }
    #[cfg(target_os = "macos")]
    {
        use std::os::macos::fs::MetadataExt;
        checks::mac_dataless(meta.st_flags())
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = meta;
        false
    }
}

/// The open handle is still a regular, non-link, local file, and the very
/// file that was checked: on Unix the same device and inode; on Windows
/// (whose file id is not in stable std) the same creation time, last write
/// time and size, so a file swapped in between the check and the open is
/// refused.
pub(super) fn same_regular_file(before: &Metadata, after: &Metadata) -> bool {
    if check_file(after).is_err() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        before.dev() == after.dev() && before.ino() == after.ino()
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        before.creation_time() == after.creation_time()
            && before.last_write_time() == after.last_write_time()
            && before.file_size() == after.file_size()
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = before;
        false
    }
}

/// Open for reading without following a final link: Unix
/// `O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC` (a FIFO swapped in cannot hang the
/// read), Windows `FILE_FLAG_OPEN_REPARSE_POINT` (a link swapped in is
/// opened as itself and then refused by the handle check).
pub(super) fn open_no_follow(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let Some(flags) = checks::unix_open_flags() else {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "no safe open on this system",
            ));
        };
        options.custom_flags(flags);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(checks::WIN_OPEN_REPARSE_POINT);
    }
    options.open(path)
}
