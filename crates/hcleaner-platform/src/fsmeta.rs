//! File metadata helpers: reparse points, cloud placeholders, sizes and timestamps.

use std::fs::Metadata;
use std::path::Path;
use std::time::SystemTime;

#[cfg(windows)]
mod attrs {
    pub const REPARSE_POINT: u32 = 0x0000_0400;
    pub const OFFLINE: u32 = 0x0000_1000;
    pub const RECALL_ON_OPEN: u32 = 0x0004_0000;
    pub const RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;
}

/// True for symbolic links and, on Windows, any reparse point (junctions, OneDrive
/// placeholders, dedup stubs...). HCleaner never follows these.
pub fn is_link_or_reparse(meta: &Metadata) -> bool {
    #[cfg(windows)]
    let reparse = {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & attrs::REPARSE_POINT != 0
    };
    #[cfg(not(windows))]
    let reparse = false;
    meta.file_type().is_symlink() || reparse
}

/// True when the file content lives in the cloud and reading it would trigger a download.
pub fn is_cloud_placeholder(meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        let a = meta.file_attributes();
        a & (attrs::OFFLINE | attrs::RECALL_ON_OPEN | attrs::RECALL_ON_DATA_ACCESS) != 0
    }
    #[cfg(not(windows))]
    {
        let _ = meta;
        false
    }
}

pub fn system_time_ns(t: SystemTime) -> i64 {
    match t.duration_since(SystemTime::UNIX_EPOCH) {
        Ok(d) => i64::try_from(d.as_nanos()).unwrap_or(i64::MAX),
        Err(e) => -i64::try_from(e.duration().as_nanos()).unwrap_or(i64::MAX),
    }
}

pub fn modified_ns(meta: &Metadata) -> i64 {
    meta.modified().map(system_time_ns).unwrap_or(0)
}

pub fn created_ns(meta: &Metadata) -> Option<i64> {
    meta.created().ok().map(system_time_ns)
}

/// (device, inode) on Unix; `None` elsewhere.
pub fn unix_key(meta: &Metadata) -> Option<(u64, u64)> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Some((meta.dev(), meta.ino()))
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        None
    }
}

/// Size the OS reports as occupied: allocated blocks on Unix, compressed/sparse-aware size
/// on Windows (`GetCompressedFileSizeW`). It is *not* rounded up to the cluster size.
/// Falls back to the logical length when the OS cannot answer.
pub fn size_on_disk(path: &Path, meta: &Metadata) -> u64 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let _ = path;
        meta.blocks().saturating_mul(512)
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Foundation::{GetLastError, NO_ERROR};
        use windows_sys::Win32::Storage::FileSystem::GetCompressedFileSizeW;
        let wide: Vec<u16> = path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let mut high: u32 = 0;
        // SAFETY: `wide` is NUL-terminated and outlives the call; `high` is a valid out pointer.
        let low = unsafe { GetCompressedFileSizeW(wide.as_ptr(), &mut high) };
        if low == u32::MAX && unsafe { GetLastError() } != NO_ERROR {
            return meta.len();
        }
        (u64::from(high) << 32) | u64::from(low)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = path;
        meta.len()
    }
}

/// True when the drive that holds `path` is a fixed local disk (the only place a Recycle Bin
/// is reliable). Always true on non-Windows platforms.
pub fn is_fixed_local_drive(path: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use std::path::Component;
        use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
        const DRIVE_FIXED: u32 = 3;
        let mut root = std::path::PathBuf::new();
        for c in path.components() {
            match c {
                Component::Prefix(p) => root.push(p.as_os_str()),
                Component::RootDir => {
                    root.push(c.as_os_str());
                    break;
                }
                _ => break,
            }
        }
        if root.as_os_str().is_empty() {
            return false;
        }
        let wide: Vec<u16> = root
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: `wide` is a valid NUL-terminated wide string.
        unsafe { GetDriveTypeW(wide.as_ptr()) == DRIVE_FIXED }
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_file_is_not_a_link_and_reports_sizes() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("a.txt");
        std::fs::write(&f, b"hello").unwrap();
        let m = std::fs::symlink_metadata(&f).unwrap();
        assert!(!is_link_or_reparse(&m));
        assert!(!is_cloud_placeholder(&m));
        assert!(modified_ns(&m) > 0);
        assert!(size_on_disk(&f, &m) >= 5 || size_on_disk(&f, &m) == 0);
    }

    #[cfg(unix)]
    #[test]
    fn symlink_is_detected() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("t");
        std::fs::create_dir(&target).unwrap();
        let link = dir.path().join("l");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let m = std::fs::symlink_metadata(&link).unwrap();
        assert!(is_link_or_reparse(&m));
    }
}
