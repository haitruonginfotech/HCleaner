//! Shared domain types for HCleaner. No filesystem or OS access lives here.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Risk classification of a rule or scan item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RiskLevel {
    /// Regenerable or disposable data; selected by default.
    Safe,
    /// The user must look at it before removing; never selected by default.
    ReviewRequired,
    /// Never removable. Items with this level can never enter a cleanup plan.
    Protected,
}

/// What kind of data a rule targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    UserTemp,
    AppCache,
    BrowserCache,
    ThumbnailCache,
    Logs,
    InstallLeftovers,
    CrashDumps,
    DeveloperCache,
    Duplicates,
}

impl Category {
    pub fn as_str(&self) -> &'static str {
        match self {
            Category::UserTemp => "user_temp",
            Category::AppCache => "app_cache",
            Category::BrowserCache => "browser_cache",
            Category::ThumbnailCache => "thumbnail_cache",
            Category::Logs => "logs",
            Category::InstallLeftovers => "install_leftovers",
            Category::CrashDumps => "crash_dumps",
            Category::DeveloperCache => "developer_cache",
            Category::Duplicates => "duplicates",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    File,
    Directory,
}

/// Identity of an entry captured at scan time and re-checked right before cleanup.
///
/// For a directory the numbers are aggregated over the whole subtree, so any added,
/// removed, grown or touched file changes the fingerprint ("changed directory structure").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fingerprint {
    pub kind: EntryKind,
    /// Logical bytes (sum over the subtree for directories).
    pub logical_bytes: u64,
    /// Number of files in the subtree (1 for a file).
    pub file_count: u64,
    /// Number of directories in the subtree (0 for a file).
    pub dir_count: u64,
    /// Newest modification time in the subtree, ns since the Unix epoch.
    pub newest_modified_ns: i64,
    /// Creation time of the entry itself when the OS reports it. A replaced entry gets a new one.
    pub created_ns: Option<i64>,
    /// (device, inode) on Unix. `None` on Windows.
    pub unix_key: Option<(u64, u64)>,
}

/// One removable candidate found by a read-only scan.
#[derive(Debug, Clone)]
pub struct ScanItem {
    /// Backend-generated id. The UI only ever refers to items by this id.
    pub id: String,
    pub rule_id: String,
    pub category: Category,
    pub application: String,
    /// Path as reported by the scan.
    pub path: PathBuf,
    /// Canonical path at scan time (symlinks and junctions resolved).
    pub real_path: PathBuf,
    /// Canonical scan root the item belongs to; the approved root for cleanup.
    pub root: PathBuf,
    pub kind: EntryKind,
    pub logical_bytes: u64,
    /// Compression/sparse-aware size reported by the OS; not rounded to clusters.
    pub size_on_disk: u64,
    pub file_count: u64,
    pub modified_unix: i64,
    pub risk: RiskLevel,
    pub selected_by_default: bool,
    /// Whether the owning application recreates this data by itself.
    pub regenerates: bool,
    pub fingerprint: Fingerprint,
}

/// Cooperative cancellation shared between the UI thread and workers.
#[derive(Debug, Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

pub fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// Process-unique id with a time prefix, e.g. `s18f3a9c2e1-1`.
pub fn new_id(prefix: &str) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed) + 1;
    format!("{prefix}{:x}-{n}", nanos & 0xffff_ffff_ffff)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique() {
        let a = new_id("s");
        let b = new_id("s");
        assert_ne!(a, b);
    }

    #[test]
    fn cancel_token_is_shared() {
        let t = CancelToken::new();
        let c = t.clone();
        assert!(!c.is_cancelled());
        t.cancel();
        assert!(c.is_cancelled());
    }

    #[test]
    fn risk_serializes_screaming() {
        let json = serde_json::to_string(&RiskLevel::ReviewRequired).unwrap();
        assert_eq!(json, "\"REVIEW_REQUIRED\"");
    }
}
