//! Read-only subtree measurement shared by the scanner and the pre-cleanup revalidation.
//! It never follows links and stops at the first thing that makes an entry unsafe.

use crate::policy::{ExclusionSet, SafetyPolicy};
use hcleaner_core::{CancelToken, EntryKind, Fingerprint};
use hcleaner_platform::fsmeta;
use std::fs::{self, Metadata};
use std::path::Path;

/// What the walk is checked against.
pub struct Guard<'a> {
    pub policy: &'a SafetyPolicy,
    pub exclusions: &'a ExclusionSet,
}

/// Why a subtree cannot be offered for removal as a whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blocker {
    ReparsePoint,
    CloudPlaceholder,
    Excluded,
    ProtectedName,
    Cancelled,
}

#[derive(Debug, Clone, Default)]
pub struct Measure {
    pub files: u64,
    pub dirs: u64,
    pub logical: u64,
    pub on_disk: u64,
    pub newest_ns: i64,
    /// Entries that could not be read (access denied...). They stay in the tree.
    pub unreadable: u64,
    pub blocker: Option<Blocker>,
}

fn visit_entry(guard: &Guard<'_>, path: &Path, name: &str, meta: &Metadata) -> Option<Blocker> {
    if fsmeta::is_link_or_reparse(meta) {
        return Some(Blocker::ReparsePoint);
    }
    if fsmeta::is_cloud_placeholder(meta) {
        return Some(Blocker::CloudPlaceholder);
    }
    if guard.exclusions.covers(path) {
        return Some(Blocker::Excluded);
    }
    if guard.policy.name_is_protected(name, meta.is_dir()) {
        return Some(Blocker::ProtectedName);
    }
    None
}

/// Iteratively measures `root` (a file or directory) using `symlink_metadata` only.
/// `on_entry` is called for every visited entry so callers can report progress.
pub fn measure_tree(
    root: &Path,
    root_meta: &Metadata,
    guard: &Guard<'_>,
    cancel: &CancelToken,
    on_entry: &mut dyn FnMut(),
) -> Measure {
    let mut m = Measure {
        newest_ns: fsmeta::modified_ns(root_meta),
        ..Default::default()
    };
    let name = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if let Some(b) = visit_entry(guard, root, &name, root_meta) {
        m.blocker = Some(b);
        return m;
    }
    if !root_meta.is_dir() {
        m.files = 1;
        m.logical = root_meta.len();
        m.on_disk = fsmeta::size_on_disk(root, root_meta);
        on_entry();
        return m;
    }

    m.dirs = 1;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if cancel.is_cancelled() {
            m.blocker = Some(Blocker::Cancelled);
            return m;
        }
        let rd = match fs::read_dir(&dir) {
            Ok(rd) => rd,
            Err(_) => {
                m.unreadable += 1;
                continue;
            }
        };
        for entry in rd {
            let Ok(entry) = entry else {
                m.unreadable += 1;
                continue;
            };
            let path = entry.path();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                m.unreadable += 1;
                continue;
            };
            let name = entry.file_name().to_string_lossy().into_owned();
            if let Some(b) = visit_entry(guard, &path, &name, &meta) {
                m.blocker = Some(b);
                return m;
            }
            on_entry();
            m.newest_ns = m.newest_ns.max(fsmeta::modified_ns(&meta));
            if meta.is_dir() {
                m.dirs += 1;
                stack.push(path);
            } else {
                m.files += 1;
                m.logical = m.logical.saturating_add(meta.len());
                m.on_disk = m.on_disk.saturating_add(fsmeta::size_on_disk(&path, &meta));
            }
        }
    }
    m
}

/// Builds the identity fingerprint from an already-completed measurement.
pub fn fingerprint_from_measure(meta: &Metadata, m: &Measure) -> Fingerprint {
    Fingerprint {
        kind: if meta.is_dir() {
            EntryKind::Directory
        } else {
            EntryKind::File
        },
        logical_bytes: m.logical,
        file_count: m.files,
        dir_count: m.dirs.saturating_sub(u64::from(meta.is_dir())),
        newest_modified_ns: m.newest_ns,
        created_ns: fsmeta::created_ns(meta),
        unix_key: fsmeta::unix_key(meta),
    }
}

/// Computes the identity fingerprint of an entry as it is right now.
pub fn fingerprint_of(
    path: &Path,
    meta: &Metadata,
    guard: &Guard<'_>,
    cancel: &CancelToken,
) -> Result<(Fingerprint, Measure), Blocker> {
    let m = measure_tree(path, meta, guard, cancel, &mut || {});
    if let Some(b) = m.blocker {
        return Err(b);
    }
    Ok((fingerprint_from_measure(meta, &m), m))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pathutil::PathCmp;
    use std::fs;

    fn guard_parts() -> (SafetyPolicy, ExclusionSet) {
        (
            SafetyPolicy::new(PathCmp::new(false), vec![]),
            ExclusionSet::new(PathCmp::new(false)),
        )
    }

    #[test]
    fn measures_files_dirs_and_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("cache");
        fs::create_dir_all(root.join("a/b")).unwrap();
        fs::write(root.join("x.bin"), vec![0u8; 100]).unwrap();
        fs::write(root.join("a/y.bin"), vec![0u8; 50]).unwrap();
        fs::write(root.join("a/b/z.bin"), vec![0u8; 25]).unwrap();
        let (p, e) = guard_parts();
        let g = Guard {
            policy: &p,
            exclusions: &e,
        };
        let meta = fs::symlink_metadata(&root).unwrap();
        let m = measure_tree(&root, &meta, &g, &CancelToken::new(), &mut || {});
        assert_eq!((m.files, m.dirs, m.logical), (3, 3, 175));
        assert!(m.blocker.is_none());
    }

    #[test]
    fn handles_unicode_and_vietnamese_names() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Thư mục tạm");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("Tệp đã lưu — bản 1.tmp"), b"abc").unwrap();
        let (p, e) = guard_parts();
        let g = Guard {
            policy: &p,
            exclusions: &e,
        };
        let meta = fs::symlink_metadata(&root).unwrap();
        let m = measure_tree(&root, &meta, &g, &CancelToken::new(), &mut || {});
        assert_eq!((m.files, m.logical), (1, 3));
    }

    #[test]
    fn empty_directory_is_measured_as_empty() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("empty");
        fs::create_dir(&root).unwrap();
        let (p, e) = guard_parts();
        let g = Guard {
            policy: &p,
            exclusions: &e,
        };
        let meta = fs::symlink_metadata(&root).unwrap();
        let m = measure_tree(&root, &meta, &g, &CancelToken::new(), &mut || {});
        assert_eq!((m.files, m.logical, m.dirs), (0, 0, 1));
    }

    #[test]
    fn exclusion_inside_blocks_the_whole_directory() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("cache");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("keep.txt"), b"k").unwrap();
        fs::write(root.join("junk.txt"), b"j").unwrap();
        let (p, mut e) = guard_parts();
        e.add(root.join("keep.txt"));
        let g = Guard {
            policy: &p,
            exclusions: &e,
        };
        let meta = fs::symlink_metadata(&root).unwrap();
        let m = measure_tree(&root, &meta, &g, &CancelToken::new(), &mut || {});
        assert_eq!(m.blocker, Some(Blocker::Excluded));
    }

    #[test]
    fn protected_names_inside_block_the_directory() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("proj");
        fs::create_dir_all(root.join(".git")).unwrap();
        let (p, e) = guard_parts();
        let g = Guard {
            policy: &p,
            exclusions: &e,
        };
        let meta = fs::symlink_metadata(&root).unwrap();
        let m = measure_tree(&root, &meta, &g, &CancelToken::new(), &mut || {});
        assert_eq!(m.blocker, Some(Blocker::ProtectedName));
    }

    #[test]
    fn cancellation_stops_the_walk() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("c");
        fs::create_dir_all(root.join("a")).unwrap();
        fs::write(root.join("a/f"), b"1").unwrap();
        let (p, e) = guard_parts();
        let g = Guard {
            policy: &p,
            exclusions: &e,
        };
        let cancel = CancelToken::new();
        cancel.cancel();
        let meta = fs::symlink_metadata(&root).unwrap();
        let m = measure_tree(&root, &meta, &g, &cancel, &mut || {});
        assert_eq!(m.blocker, Some(Blocker::Cancelled));
    }

    #[cfg(unix)]
    #[test]
    fn symlink_loop_is_not_followed() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("loop");
        fs::create_dir_all(&root).unwrap();
        std::os::unix::fs::symlink(&root, root.join("self")).unwrap();
        let (p, e) = guard_parts();
        let g = Guard {
            policy: &p,
            exclusions: &e,
        };
        let meta = fs::symlink_metadata(&root).unwrap();
        let m = measure_tree(&root, &meta, &g, &CancelToken::new(), &mut || {});
        assert_eq!(m.blocker, Some(Blocker::ReparsePoint));
    }
}
