//! Duplicate finder. Like the rule scanner it is **read-only**: it lists directories, reads
//! file contents to hash them and never changes anything.
//!
//! Pipeline: walk the chosen folders -> group by size -> hash the first 64 KiB -> hash the
//! whole file with BLAKE3. Only files whose complete hashes match are reported as copies.
//! Every reported copy becomes a [`ScanItem`] whose approved root is its own parent folder,
//! so the normal safety engine can re-validate it right before it is recycled.

use hcleaner_core::{CancelToken, Category, EntryKind, RiskLevel, ScanItem, new_id, now_unix};
use hcleaner_platform::fsmeta;
use hcleaner_safety::{ExclusionSet, Guard, SafetyPolicy, canonical, fingerprint_of};
use rayon::prelude::*;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Rule id given to every duplicate item (used for history and translations).
pub const DUPLICATE_RULE_ID: &str = "dup.files";

const PARTIAL_BYTES: u64 = 64 * 1024;
/// Folders that only ever hold machine-managed copies; never walked.
const SKIPPED_DIR_NAMES: &[&str] = &["node_modules", "$recycle.bin", "system volume information"];

#[derive(Debug, Clone)]
pub struct DupConfig {
    /// Files smaller than this are ignored.
    pub min_size_bytes: u64,
    pub workers: usize,
}

impl Default for DupConfig {
    fn default() -> Self {
        Self {
            min_size_bytes: 1024 * 1024,
            workers: 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DupPhase {
    Listing,
    Hashing,
}

#[derive(Debug, Clone)]
pub struct DupProgress {
    pub phase: DupPhase,
    pub files_examined: u64,
    pub candidates: u64,
    pub hashed: u64,
    pub to_hash: u64,
}

#[derive(Debug, Clone)]
pub struct DupGroup {
    pub id: String,
    /// Size of one copy in bytes.
    pub size: u64,
    /// Ids of the member [`ScanItem`]s, oldest first.
    pub item_ids: Vec<String>,
}

impl DupGroup {
    /// Bytes that would be freed by keeping a single copy.
    pub fn wasted_bytes(&self) -> u64 {
        self.size * (self.item_ids.len() as u64).saturating_sub(1)
    }
}

#[derive(Debug, Clone, Default)]
pub struct DupSkipped {
    pub too_small: u64,
    pub excluded: u64,
    pub protected: u64,
    pub reparse_point: u64,
    pub cloud_placeholder: u64,
    pub unreadable: u64,
}

#[derive(Debug, Clone)]
pub struct DupReport {
    pub session_id: String,
    pub started_unix: i64,
    pub duration_ms: u64,
    pub cancelled: bool,
    pub files_examined: u64,
    pub groups: Vec<DupGroup>,
    pub items: Vec<ScanItem>,
    pub wasted_bytes: u64,
    pub skipped: DupSkipped,
}

struct Candidate {
    path: PathBuf,
    size: u64,
}

struct Throttle {
    last: Mutex<Instant>,
}

impl Throttle {
    fn new() -> Self {
        Self {
            last: Mutex::new(Instant::now() - Duration::from_secs(1)),
        }
    }
    fn ready(&self) -> bool {
        match self.last.try_lock() {
            Ok(mut t) if t.elapsed() >= Duration::from_millis(100) => {
                *t = Instant::now();
                true
            }
            _ => false,
        }
    }
}

fn path_key(p: &Path) -> String {
    let s = p.to_string_lossy();
    if cfg!(windows) {
        s.to_lowercase()
    } else {
        s.into_owned()
    }
}

/// Hashes at most `limit` bytes of a file (`None` = all of it). `None` on I/O error or cancel.
fn hash_file(path: &Path, limit: Option<u64>, cancel: &CancelToken) -> Option<[u8; 32]> {
    let mut f = File::open(path).ok()?;
    let mut h = blake3::Hasher::new();
    let mut buf = vec![0u8; 256 * 1024];
    let mut left = limit.unwrap_or(u64::MAX);
    while left > 0 {
        if cancel.is_cancelled() {
            return None;
        }
        let want = buf.len().min(usize::try_from(left).unwrap_or(usize::MAX));
        let n = f.read(&mut buf[..want]).ok()?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        left -= n as u64;
    }
    Some(*h.finalize().as_bytes())
}

/// What the directory walk is checked against.
struct WalkCtx<'a> {
    policy: &'a SafetyPolicy,
    exclusions: &'a ExclusionSet,
    config: &'a DupConfig,
    cancel: &'a CancelToken,
}

fn list_files(
    folders: &[PathBuf],
    ctx: &WalkCtx<'_>,
    skipped: &mut DupSkipped,
    examined: &AtomicU64,
    emit: &dyn Fn(),
) -> Vec<Candidate> {
    let WalkCtx {
        policy,
        exclusions,
        config,
        cancel,
    } = *ctx;
    let mut out: Vec<Candidate> = Vec::new();
    let mut seen: HashMap<String, ()> = HashMap::new();
    let mut stack: Vec<PathBuf> = folders.to_vec();
    while let Some(dir) = stack.pop() {
        if cancel.is_cancelled() {
            break;
        }
        let Ok(rd) = fs::read_dir(&dir) else {
            skipped.unreadable += 1;
            continue;
        };
        for entry in rd.flatten() {
            let path = entry.path();
            let Ok(meta) = entry.metadata() else {
                skipped.unreadable += 1;
                continue;
            };
            examined.fetch_add(1, Ordering::Relaxed);
            emit();
            let name = entry.file_name().to_string_lossy().into_owned();
            if fsmeta::is_link_or_reparse(&meta) {
                skipped.reparse_point += 1;
                continue;
            }
            if fsmeta::is_cloud_placeholder(&meta) {
                skipped.cloud_placeholder += 1;
                continue;
            }
            if exclusions.covers(&path) {
                skipped.excluded += 1;
                continue;
            }
            if policy.name_is_protected(&name, meta.is_dir()) || policy.check(&path).is_err() {
                skipped.protected += 1;
                continue;
            }
            if meta.is_dir() {
                if !SKIPPED_DIR_NAMES.contains(&name.to_ascii_lowercase().as_str()) {
                    stack.push(path);
                }
            } else if meta.is_file() {
                if meta.len() < config.min_size_bytes || meta.len() == 0 {
                    skipped.too_small += 1;
                } else if seen.insert(path_key(&path), ()).is_none() {
                    out.push(Candidate {
                        path,
                        size: meta.len(),
                    });
                }
            }
        }
    }
    out
}

/// Finds files with identical content below the (already canonical) `folders`.
pub fn find_duplicates(
    folders: &[PathBuf],
    policy: &SafetyPolicy,
    exclusions: &ExclusionSet,
    config: &DupConfig,
    cancel: &CancelToken,
    on_progress: &(dyn Fn(DupProgress) + Sync),
) -> DupReport {
    let start = Instant::now();
    let started_unix = now_unix();
    let examined = AtomicU64::new(0);
    let throttle = Throttle::new();
    let mut skipped = DupSkipped::default();

    let emit_listing = || {
        if throttle.ready() {
            on_progress(DupProgress {
                phase: DupPhase::Listing,
                files_examined: examined.load(Ordering::Relaxed),
                candidates: 0,
                hashed: 0,
                to_hash: 0,
            });
        }
    };
    let ctx = WalkCtx {
        policy,
        exclusions,
        config,
        cancel,
    };
    let candidates = list_files(folders, &ctx, &mut skipped, &examined, &emit_listing);

    // 1. Same size.
    let mut by_size: HashMap<u64, Vec<Candidate>> = HashMap::new();
    for c in candidates {
        by_size.entry(c.size).or_default().push(c);
    }
    by_size.retain(|_, v| v.len() > 1);
    let size_groups: Vec<(u64, Vec<Candidate>)> = by_size.into_iter().collect();
    let to_hash: u64 = size_groups.iter().map(|(_, v)| v.len() as u64).sum();

    let hashed = AtomicU64::new(0);
    let unreadable = AtomicU64::new(0);
    let files_examined = examined.load(Ordering::Relaxed);
    let emit_hashing = || {
        if throttle.ready() {
            on_progress(DupProgress {
                phase: DupPhase::Hashing,
                files_examined,
                candidates: to_hash,
                hashed: hashed.load(Ordering::Relaxed),
                to_hash,
            });
        }
    };
    emit_hashing();

    // 2 + 3. Partial hash, then full hash for what still matches.
    let hash_all = |groups: Vec<(u64, Vec<Candidate>)>| -> Vec<(u64, Vec<PathBuf>)> {
        groups
            .into_par_iter()
            .flat_map_iter(|(size, files)| {
                let mut partial: HashMap<[u8; 32], Vec<Candidate>> = HashMap::new();
                for c in files {
                    if cancel.is_cancelled() {
                        return Vec::new();
                    }
                    match hash_file(&c.path, Some(PARTIAL_BYTES), cancel) {
                        Some(h) => partial.entry(h).or_default().push(c),
                        None => {
                            unreadable.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                    hashed.fetch_add(1, Ordering::Relaxed);
                    emit_hashing();
                }
                let mut found: Vec<(u64, Vec<PathBuf>)> = Vec::new();
                for (_, same_start) in partial {
                    if same_start.len() < 2 {
                        continue;
                    }
                    let mut full: HashMap<[u8; 32], Vec<PathBuf>> = HashMap::new();
                    for c in same_start {
                        if cancel.is_cancelled() {
                            return Vec::new();
                        }
                        let h = if size <= PARTIAL_BYTES {
                            hash_file(&c.path, Some(PARTIAL_BYTES), cancel)
                        } else {
                            hash_file(&c.path, None, cancel)
                        };
                        match h {
                            Some(h) => full.entry(h).or_default().push(c.path),
                            None => {
                                unreadable.fetch_add(1, Ordering::Relaxed);
                            }
                        }
                        emit_hashing();
                    }
                    for (_, paths) in full {
                        if paths.len() > 1 {
                            found.push((size, paths));
                        }
                    }
                }
                found
            })
            .collect()
    };
    let matched = match rayon::ThreadPoolBuilder::new()
        .num_threads(config.workers.max(1))
        .build()
    {
        Ok(pool) => pool.install(|| hash_all(size_groups)),
        Err(_) => hash_all(size_groups),
    };
    skipped.unreadable += unreadable.load(Ordering::Relaxed);

    // Turn matches into items, re-measuring every file with the safety engine.
    let guard = Guard { policy, exclusions };
    let mut groups: Vec<DupGroup> = Vec::new();
    let mut items: Vec<ScanItem> = Vec::new();
    if !cancel.is_cancelled() {
        for (size, paths) in matched {
            let mut members: Vec<ScanItem> = Vec::new();
            for path in paths {
                let Ok(meta) = fs::symlink_metadata(&path) else {
                    continue;
                };
                let Ok((fp, m)) = fingerprint_of(&path, &meta, &guard, cancel) else {
                    continue;
                };
                let Ok(real) = canonical(&path) else {
                    continue;
                };
                let Some(root) = real.parent().map(Path::to_path_buf) else {
                    continue;
                };
                if m.logical != size {
                    continue; // changed while we were hashing
                }
                members.push(ScanItem {
                    id: new_id("d"),
                    rule_id: DUPLICATE_RULE_ID.into(),
                    category: Category::Duplicates,
                    application: "Duplicate files".into(),
                    path: path.clone(),
                    real_path: real,
                    root,
                    kind: EntryKind::File,
                    logical_bytes: m.logical,
                    size_on_disk: m.on_disk,
                    file_count: 1,
                    modified_unix: fp.newest_modified_ns / 1_000_000_000,
                    risk: RiskLevel::ReviewRequired,
                    selected_by_default: false,
                    regenerates: false,
                    fingerprint: fp,
                });
            }
            if members.len() < 2 {
                continue;
            }
            members.sort_by(|a, b| {
                a.modified_unix
                    .cmp(&b.modified_unix)
                    .then_with(|| a.path.cmp(&b.path))
            });
            groups.push(DupGroup {
                id: new_id("g"),
                size,
                item_ids: members.iter().map(|i| i.id.clone()).collect(),
            });
            items.extend(members);
        }
    }
    groups.sort_by(|a, b| {
        b.wasted_bytes()
            .cmp(&a.wasted_bytes())
            .then_with(|| a.id.cmp(&b.id))
    });
    let wasted_bytes = groups.iter().map(DupGroup::wasted_bytes).sum();
    DupReport {
        session_id: new_id("ds"),
        started_unix,
        duration_ms: start.elapsed().as_millis() as u64,
        cancelled: cancel.is_cancelled(),
        files_examined,
        groups,
        items,
        wasted_bytes,
        skipped,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hcleaner_safety::PathCmp;

    fn policy() -> SafetyPolicy {
        SafetyPolicy::new(PathCmp::new(false), vec![])
    }
    fn excl() -> ExclusionSet {
        ExclusionSet::new(PathCmp::new(false))
    }
    fn cfg(min: u64) -> DupConfig {
        DupConfig {
            min_size_bytes: min,
            workers: 2,
        }
    }
    fn run(root: &Path, min: u64) -> DupReport {
        let root = canonical(root).unwrap();
        find_duplicates(
            &[root],
            &policy(),
            &excl(),
            &cfg(min),
            &CancelToken::new(),
            &|_| {},
        )
    }
    fn write(p: &Path, bytes: &[u8]) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, bytes).unwrap();
    }

    #[test]
    fn identical_files_are_grouped_and_unique_ones_are_not() {
        let t = tempfile::tempdir().unwrap();
        write(&t.path().join("a/photo.jpg"), &[7u8; 5000]);
        write(&t.path().join("b/copy of photo.jpg"), &[7u8; 5000]);
        write(&t.path().join("c/third.jpg"), &[7u8; 5000]);
        write(&t.path().join("a/other.jpg"), &[8u8; 5000]); // same size, other content
        write(&t.path().join("a/unique.bin"), &[1u8; 777]);
        let r = run(t.path(), 100);
        assert_eq!(r.groups.len(), 1);
        assert_eq!(r.groups[0].item_ids.len(), 3);
        assert_eq!(r.items.len(), 3);
        assert_eq!(r.wasted_bytes, 10_000);
        for i in &r.items {
            assert_eq!(i.risk, RiskLevel::ReviewRequired);
            assert!(!i.selected_by_default);
            assert_eq!(i.root, i.real_path.parent().unwrap());
        }
    }

    #[test]
    fn same_prefix_but_different_tail_is_not_a_duplicate() {
        let t = tempfile::tempdir().unwrap();
        let mut a = vec![5u8; 300 * 1024];
        let mut b = a.clone();
        a[300 * 1024 - 1] = 1;
        b[300 * 1024 - 1] = 2;
        write(&t.path().join("a.bin"), &a);
        write(&t.path().join("b.bin"), &b);
        assert!(run(t.path(), 100).groups.is_empty());
    }

    #[test]
    fn large_identical_files_match_on_the_full_hash() {
        let t = tempfile::tempdir().unwrap();
        let data = vec![9u8; 300 * 1024];
        write(&t.path().join("a.bin"), &data);
        write(&t.path().join("sub/b.bin"), &data);
        let r = run(t.path(), 100);
        assert_eq!(r.groups.len(), 1);
        assert_eq!(r.groups[0].size, 300 * 1024);
    }

    #[test]
    fn small_and_empty_files_are_ignored() {
        let t = tempfile::tempdir().unwrap();
        write(&t.path().join("a.txt"), b"tiny");
        write(&t.path().join("b.txt"), b"tiny");
        write(&t.path().join("e1"), b"");
        write(&t.path().join("e2"), b"");
        let r = run(t.path(), 100);
        assert!(r.groups.is_empty());
        assert!(r.skipped.too_small >= 4);
    }

    #[test]
    fn protected_names_and_machine_folders_are_never_offered() {
        let t = tempfile::tempdir().unwrap();
        let data = vec![3u8; 2000];
        write(&t.path().join("real/one.dat"), &data);
        write(&t.path().join("real2/two.dat"), &data);
        write(&t.path().join(".env"), &data);
        write(&t.path().join("x/.env"), &data);
        write(&t.path().join("keys/server.pem"), &data);
        write(&t.path().join("db/data.sqlite"), &data);
        write(&t.path().join("proj/.git/obj"), &data);
        write(&t.path().join("proj/node_modules/pkg/f.js"), &data);
        let r = run(t.path(), 100);
        assert_eq!(
            r.items.len(),
            2,
            "only the two ordinary copies: {:?}",
            r.items
        );
        assert!(
            r.items
                .iter()
                .all(|i| i.path.to_string_lossy().contains("real"))
        );
    }

    #[test]
    fn excluded_paths_are_skipped() {
        let t = tempfile::tempdir().unwrap();
        let root = canonical(t.path()).unwrap();
        let data = vec![4u8; 2000];
        write(&root.join("keep/a.dat"), &data);
        write(&root.join("keep/b.dat"), &data);
        write(&root.join("skip/c.dat"), &data);
        let mut e = excl();
        e.add(root.join("skip"));
        let r = find_duplicates(
            &[root],
            &policy(),
            &e,
            &cfg(100),
            &CancelToken::new(),
            &|_| {},
        );
        assert_eq!(r.items.len(), 2);
    }

    #[test]
    fn overlapping_folders_do_not_double_count() {
        let t = tempfile::tempdir().unwrap();
        let root = canonical(t.path()).unwrap();
        let data = vec![6u8; 2000];
        write(&root.join("a/x.dat"), &data);
        write(&root.join("b/y.dat"), &data);
        let r = find_duplicates(
            &[root.clone(), root.join("a")],
            &policy(),
            &excl(),
            &cfg(100),
            &CancelToken::new(),
            &|_| {},
        );
        assert_eq!(r.items.len(), 2);
    }

    #[test]
    fn cancelled_scan_reports_nothing() {
        let t = tempfile::tempdir().unwrap();
        let data = vec![2u8; 2000];
        write(&t.path().join("a"), &data);
        write(&t.path().join("b"), &data);
        let cancel = CancelToken::new();
        cancel.cancel();
        let root = canonical(t.path()).unwrap();
        let r = find_duplicates(&[root], &policy(), &excl(), &cfg(100), &cancel, &|_| {});
        assert!(r.cancelled);
        assert!(r.items.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_copies_are_not_followed() {
        let t = tempfile::tempdir().unwrap();
        let data = vec![1u8; 2000];
        write(&t.path().join("a.dat"), &data);
        std::os::unix::fs::symlink(t.path().join("a.dat"), t.path().join("link.dat")).unwrap();
        let r = run(t.path(), 100);
        assert!(r.groups.is_empty());
        assert_eq!(r.skipped.reparse_point, 1);
    }
}
