//! Local application storage (SQLite). Nothing in here ever leaves the machine.
//!
//! Privacy: only what the history screen needs is stored; paths are expected to arrive
//! already redacted (profile folder replaced by `%USERPROFILE%`), and no credentials or
//! browser data exist in this schema.

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum DbError {
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, DbError>;

const MIGRATIONS: &[(i64, &str)] = &[(
    1,
    r#"
CREATE TABLE settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    updated_unix INTEGER NOT NULL
);
CREATE TABLE exclusions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    path TEXT NOT NULL UNIQUE,
    kind TEXT NOT NULL CHECK (kind IN ('file', 'folder')),
    created_unix INTEGER NOT NULL
);
CREATE TABLE scan_sessions (
    id TEXT PRIMARY KEY,
    started_unix INTEGER NOT NULL,
    duration_ms INTEGER NOT NULL,
    cancelled INTEGER NOT NULL,
    entries_examined INTEGER NOT NULL
);
CREATE INDEX idx_scan_sessions_started ON scan_sessions(started_unix DESC);
CREATE TABLE scan_summaries (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id TEXT NOT NULL REFERENCES scan_sessions(id) ON DELETE CASCADE,
    rule_id TEXT NOT NULL,
    status TEXT NOT NULL,
    items INTEGER NOT NULL,
    logical_bytes INTEGER NOT NULL,
    size_on_disk INTEGER NOT NULL
);
CREATE INDEX idx_scan_summaries_session ON scan_summaries(session_id);
CREATE TABLE cleanup_sessions (
    id TEXT PRIMARY KEY,
    started_unix INTEGER NOT NULL,
    duration_ms INTEGER NOT NULL,
    dry_run INTEGER NOT NULL,
    cancelled INTEGER NOT NULL,
    recycled_items INTEGER NOT NULL,
    recycled_bytes INTEGER NOT NULL,
    recycled_files INTEGER NOT NULL,
    would_recycle_items INTEGER NOT NULL,
    would_recycle_bytes INTEGER NOT NULL,
    skipped_items INTEGER NOT NULL,
    failed_items INTEGER NOT NULL,
    cancelled_items INTEGER NOT NULL
);
CREATE INDEX idx_cleanup_sessions_started ON cleanup_sessions(started_unix DESC);
CREATE TABLE cleanup_results (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id TEXT NOT NULL REFERENCES cleanup_sessions(id) ON DELETE CASCADE,
    rule_id TEXT NOT NULL,
    display_path TEXT NOT NULL,
    logical_bytes INTEGER NOT NULL,
    file_count INTEGER NOT NULL,
    outcome TEXT NOT NULL,
    detail TEXT
);
CREATE INDEX idx_cleanup_results_session ON cleanup_results(session_id);
"#,
)];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ScanRuleRecord {
    pub rule_id: String,
    pub status: String,
    pub items: u64,
    pub logical_bytes: u64,
    pub size_on_disk: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ScanRecord {
    pub session_id: String,
    pub started_unix: i64,
    pub duration_ms: u64,
    pub cancelled: bool,
    pub entries_examined: u64,
    pub rules: Vec<ScanRuleRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct CleanupRecord {
    pub id: String,
    pub started_unix: i64,
    pub duration_ms: u64,
    pub dry_run: bool,
    pub cancelled: bool,
    pub recycled_items: u64,
    pub recycled_bytes: u64,
    pub recycled_files: u64,
    pub would_recycle_items: u64,
    pub would_recycle_bytes: u64,
    pub skipped_items: u64,
    pub failed_items: u64,
    pub cancelled_items: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CleanupItemRecord {
    pub rule_id: String,
    pub display_path: String,
    pub logical_bytes: u64,
    pub file_count: u64,
    /// `recycled`, `would_recycle`, `skipped`, `failed` or `cancelled`.
    pub outcome: String,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExclusionRecord {
    pub path: String,
    /// `file` or `folder`.
    pub kind: String,
    pub created_unix: i64,
}

pub struct Database {
    conn: Connection,
    recovered: bool,
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

impl Database {
    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        Self::init(conn, false)
    }

    /// Opens (creating if needed) the database file. A corrupt file is renamed to
    /// `*.corrupt-<timestamp>` and replaced by a fresh database; `was_recovered()` tells.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
            restrict_dir(dir);
        }
        match Self::try_open(path) {
            Ok(db) => Ok(db),
            Err(_) if path.exists() => {
                let backup = corrupt_name(path);
                std::fs::rename(path, &backup)?;
                for ext in ["-wal", "-shm"] {
                    let side = PathBuf::from(format!("{}{ext}", path.display()));
                    if side.exists() {
                        let _ = std::fs::rename(
                            &side,
                            PathBuf::from(format!("{}{ext}", backup.display())),
                        );
                    }
                }
                let conn = Connection::open(path)?;
                let db = Self::init(conn, true)?;
                restrict_file(path);
                Ok(db)
            }
            Err(e) => Err(e),
        }
    }

    fn try_open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        let ok: String = conn.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
        if ok != "ok" {
            return Err(DbError::Sqlite(rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CORRUPT),
                Some("quick_check failed".into()),
            )));
        }
        let db = Self::init(conn, false)?;
        restrict_file(path);
        Ok(db)
    }

    fn init(conn: Connection, recovered: bool) -> Result<Self> {
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let _ = conn.pragma_update(None, "journal_mode", "WAL");
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        let mut db = Self { conn, recovered };
        db.migrate()?;
        Ok(db)
    }

    pub fn was_recovered(&self) -> bool {
        self.recovered
    }

    fn migrate(&mut self) -> Result<()> {
        self.conn.execute_batch("CREATE TABLE IF NOT EXISTS schema_migrations (version INTEGER PRIMARY KEY, applied_unix INTEGER NOT NULL);")?;
        let current: i64 = self.conn.query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
            [],
            |r| r.get(0),
        )?;
        for (version, sql) in MIGRATIONS.iter().filter(|(v, _)| *v > current) {
            let tx = self.conn.transaction()?;
            tx.execute_batch(sql)?;
            tx.execute(
                "INSERT INTO schema_migrations (version, applied_unix) VALUES (?1, ?2)",
                params![version, now()],
            )?;
            tx.commit()?;
        }
        Ok(())
    }

    pub fn schema_version(&self) -> Result<i64> {
        Ok(self.conn.query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
            [],
            |r| r.get(0),
        )?)
    }

    // ---- settings -------------------------------------------------------------------

    pub fn get_setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![key],
                |r| r.get(0),
            )
            .optional()?)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO settings (key, value, updated_unix) VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_unix = excluded.updated_unix",
            params![key, value, now()],
        )?;
        Ok(())
    }

    pub fn reset_settings(&self) -> Result<()> {
        self.conn.execute("DELETE FROM settings", [])?;
        Ok(())
    }

    // ---- exclusions -----------------------------------------------------------------

    pub fn add_exclusion(&self, path: &str, kind: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO exclusions (path, kind, created_unix) VALUES (?1, ?2, ?3) ON CONFLICT(path) DO NOTHING",
            params![path, kind, now()],
        )?;
        Ok(())
    }

    pub fn remove_exclusion(&self, path: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM exclusions WHERE path = ?1", params![path])?;
        Ok(())
    }

    pub fn list_exclusions(&self) -> Result<Vec<ExclusionRecord>> {
        let mut st = self
            .conn
            .prepare("SELECT path, kind, created_unix FROM exclusions ORDER BY created_unix, id")?;
        let rows = st.query_map([], |r| {
            Ok(ExclusionRecord {
                path: r.get(0)?,
                kind: r.get(1)?,
                created_unix: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    // ---- scans ----------------------------------------------------------------------

    pub fn record_scan(&mut self, rec: &ScanRecord) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT OR REPLACE INTO scan_sessions (id, started_unix, duration_ms, cancelled, entries_examined) VALUES (?1,?2,?3,?4,?5)",
            params![rec.session_id, rec.started_unix, rec.duration_ms as i64, rec.cancelled, rec.entries_examined as i64],
        )?;
        for r in &rec.rules {
            tx.execute(
                "INSERT INTO scan_summaries (session_id, rule_id, status, items, logical_bytes, size_on_disk) VALUES (?1,?2,?3,?4,?5,?6)",
                params![rec.session_id, r.rule_id, r.status, r.items as i64, r.logical_bytes as i64, r.size_on_disk as i64],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Most recent scan that ran to completion.
    pub fn last_scan(&self) -> Result<Option<ScanRecord>> {
        let head = self
            .conn
            .query_row(
                "SELECT id, started_unix, duration_ms, cancelled, entries_examined FROM scan_sessions
                 WHERE cancelled = 0 ORDER BY started_unix DESC, rowid DESC LIMIT 1",
                [],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?, r.get::<_, bool>(3)?, r.get::<_, i64>(4)?)),
            )
            .optional()?;
        let Some((session_id, started_unix, duration_ms, cancelled, entries)) = head else {
            return Ok(None);
        };
        let mut st = self.conn.prepare(
            "SELECT rule_id, status, items, logical_bytes, size_on_disk FROM scan_summaries WHERE session_id = ?1 ORDER BY id",
        )?;
        let rules = st
            .query_map(params![session_id], |r| {
                Ok(ScanRuleRecord {
                    rule_id: r.get(0)?,
                    status: r.get(1)?,
                    items: r.get::<_, i64>(2)? as u64,
                    logical_bytes: r.get::<_, i64>(3)? as u64,
                    size_on_disk: r.get::<_, i64>(4)? as u64,
                })
            })?
            .collect::<std::result::Result<_, _>>()?;
        Ok(Some(ScanRecord {
            session_id,
            started_unix,
            duration_ms: duration_ms as u64,
            cancelled,
            entries_examined: entries as u64,
            rules,
        }))
    }

    // ---- cleanup history ------------------------------------------------------------

    pub fn record_cleanup(
        &mut self,
        rec: &CleanupRecord,
        items: &[CleanupItemRecord],
    ) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO cleanup_sessions (id, started_unix, duration_ms, dry_run, cancelled, recycled_items, recycled_bytes,
                recycled_files, would_recycle_items, would_recycle_bytes, skipped_items, failed_items, cancelled_items)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
            params![
                rec.id,
                rec.started_unix,
                rec.duration_ms as i64,
                rec.dry_run,
                rec.cancelled,
                rec.recycled_items as i64,
                rec.recycled_bytes as i64,
                rec.recycled_files as i64,
                rec.would_recycle_items as i64,
                rec.would_recycle_bytes as i64,
                rec.skipped_items as i64,
                rec.failed_items as i64,
                rec.cancelled_items as i64
            ],
        )?;
        for i in items {
            tx.execute(
                "INSERT INTO cleanup_results (session_id, rule_id, display_path, logical_bytes, file_count, outcome, detail)
                 VALUES (?1,?2,?3,?4,?5,?6,?7)",
                params![rec.id, i.rule_id, i.display_path, i.logical_bytes as i64, i.file_count as i64, i.outcome, i.detail],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    fn cleanup_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<CleanupRecord> {
        Ok(CleanupRecord {
            id: r.get(0)?,
            started_unix: r.get(1)?,
            duration_ms: r.get::<_, i64>(2)? as u64,
            dry_run: r.get(3)?,
            cancelled: r.get(4)?,
            recycled_items: r.get::<_, i64>(5)? as u64,
            recycled_bytes: r.get::<_, i64>(6)? as u64,
            recycled_files: r.get::<_, i64>(7)? as u64,
            would_recycle_items: r.get::<_, i64>(8)? as u64,
            would_recycle_bytes: r.get::<_, i64>(9)? as u64,
            skipped_items: r.get::<_, i64>(10)? as u64,
            failed_items: r.get::<_, i64>(11)? as u64,
            cancelled_items: r.get::<_, i64>(12)? as u64,
        })
    }

    const CLEANUP_COLS: &'static str = "id, started_unix, duration_ms, dry_run, cancelled, recycled_items, recycled_bytes, recycled_files,
        would_recycle_items, would_recycle_bytes, skipped_items, failed_items, cancelled_items";

    pub fn list_cleanups(&self, limit: u32, offset: u32) -> Result<Vec<CleanupRecord>> {
        let sql = format!(
            "SELECT {} FROM cleanup_sessions ORDER BY started_unix DESC, rowid DESC LIMIT ?1 OFFSET ?2",
            Self::CLEANUP_COLS
        );
        let mut st = self.conn.prepare(&sql)?;
        let rows = st.query_map(params![limit, offset], Self::cleanup_from_row)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Last real (non dry-run) cleanup.
    pub fn last_cleanup(&self) -> Result<Option<CleanupRecord>> {
        let sql = format!(
            "SELECT {} FROM cleanup_sessions WHERE dry_run = 0 ORDER BY started_unix DESC, rowid DESC LIMIT 1",
            Self::CLEANUP_COLS
        );
        Ok(self
            .conn
            .query_row(&sql, [], Self::cleanup_from_row)
            .optional()?)
    }

    pub fn cleanup_items(&self, session_id: &str) -> Result<Vec<CleanupItemRecord>> {
        let mut st = self.conn.prepare(
            "SELECT rule_id, display_path, logical_bytes, file_count, outcome, detail FROM cleanup_results WHERE session_id = ?1 ORDER BY id",
        )?;
        let rows = st.query_map(params![session_id], |r| {
            Ok(CleanupItemRecord {
                rule_id: r.get(0)?,
                display_path: r.get(1)?,
                logical_bytes: r.get::<_, i64>(2)? as u64,
                file_count: r.get::<_, i64>(3)? as u64,
                outcome: r.get(4)?,
                detail: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Deletes history older than `retention_days` (0 = keep everything).
    pub fn prune(&self, retention_days: u32, now_unix: i64) -> Result<u64> {
        if retention_days == 0 {
            return Ok(0);
        }
        let cutoff = now_unix - i64::from(retention_days) * 86_400;
        let a = self.conn.execute(
            "DELETE FROM cleanup_sessions WHERE started_unix < ?1",
            params![cutoff],
        )?;
        let b = self.conn.execute(
            "DELETE FROM scan_sessions WHERE started_unix < ?1",
            params![cutoff],
        )?;
        Ok((a + b) as u64)
    }

    /// "Clear application history": scans and cleanups. Settings and exclusions are kept.
    pub fn clear_history(&self) -> Result<()> {
        self.conn.execute("DELETE FROM cleanup_sessions", [])?;
        self.conn.execute("DELETE FROM scan_sessions", [])?;
        Ok(())
    }
}

fn corrupt_name(path: &Path) -> PathBuf {
    PathBuf::from(format!("{}.corrupt-{}", path.display(), now()))
}

#[cfg(unix)]
fn restrict_file(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
}
#[cfg(not(unix))]
fn restrict_file(_: &Path) {} // %LOCALAPPDATA% is already private to the user's profile

#[cfg(unix)]
fn restrict_dir(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700));
}
#[cfg(not(unix))]
fn restrict_dir(_: &Path) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn cleanup(id: &str, started: i64, dry: bool) -> CleanupRecord {
        CleanupRecord {
            id: id.into(),
            started_unix: started,
            dry_run: dry,
            recycled_items: 2,
            recycled_bytes: 300,
            recycled_files: 5,
            ..Default::default()
        }
    }

    fn item(path: &str, outcome: &str) -> CleanupItemRecord {
        CleanupItemRecord {
            rule_id: "r".into(),
            display_path: path.into(),
            logical_bytes: 10,
            file_count: 1,
            outcome: outcome.into(),
            detail: None,
        }
    }

    #[test]
    fn migrations_are_versioned_and_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("h.sqlite");
        {
            let db = Database::open(&p).unwrap();
            assert_eq!(db.schema_version().unwrap(), 1);
            db.set_setting("k", "v").unwrap();
        }
        let db = Database::open(&p).unwrap();
        assert_eq!(db.schema_version().unwrap(), 1);
        assert_eq!(db.get_setting("k").unwrap().as_deref(), Some("v"));
        assert!(!db.was_recovered());
    }

    #[test]
    fn settings_upsert_and_reset() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.get_setting("theme").unwrap(), None);
        db.set_setting("theme", "\"dark\"").unwrap();
        db.set_setting("theme", "\"light\"").unwrap();
        assert_eq!(
            db.get_setting("theme").unwrap().as_deref(),
            Some("\"light\"")
        );
        db.reset_settings().unwrap();
        assert_eq!(db.get_setting("theme").unwrap(), None);
    }

    #[test]
    fn exclusions_are_unique_and_removable() {
        let db = Database::open_in_memory().unwrap();
        db.add_exclusion("%TEMP%\\keep.txt", "file").unwrap();
        db.add_exclusion("%TEMP%\\keep.txt", "file").unwrap();
        db.add_exclusion("D:\\Projects", "folder").unwrap();
        assert_eq!(db.list_exclusions().unwrap().len(), 2);
        db.remove_exclusion("D:\\Projects").unwrap();
        let left = db.list_exclusions().unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].kind, "file");
        assert!(
            db.add_exclusion("x", "bogus").is_err(),
            "kind is constrained"
        );
    }

    #[test]
    fn cleanup_history_round_trip_and_ordering() {
        let mut db = Database::open_in_memory().unwrap();
        db.record_cleanup(
            &cleanup("c1", 100, false),
            &[item("a", "recycled"), item("b", "failed")],
        )
        .unwrap();
        db.record_cleanup(&cleanup("c2", 200, true), &[item("c", "would_recycle")])
            .unwrap();
        db.record_cleanup(&cleanup("c3", 300, false), &[]).unwrap();
        let l = db.list_cleanups(10, 0).unwrap();
        assert_eq!(
            l.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(),
            vec!["c3", "c2", "c1"]
        );
        assert_eq!(db.list_cleanups(1, 1).unwrap()[0].id, "c2");
        assert_eq!(
            db.last_cleanup().unwrap().unwrap().id,
            "c3",
            "dry runs do not count as last cleanup"
        );
        assert_eq!(db.cleanup_items("c1").unwrap().len(), 2);
        assert_eq!(db.cleanup_items("c1").unwrap()[1].outcome, "failed");
    }

    #[test]
    fn last_scan_ignores_cancelled_scans() {
        let mut db = Database::open_in_memory().unwrap();
        let rec = |id: &str, t: i64, cancelled: bool| ScanRecord {
            session_id: id.into(),
            started_unix: t,
            duration_ms: 5,
            cancelled,
            entries_examined: 9,
            rules: vec![ScanRuleRecord {
                rule_id: "r".into(),
                status: "scanned".into(),
                items: 1,
                logical_bytes: 10,
                size_on_disk: 12,
            }],
        };
        db.record_scan(&rec("s1", 100, false)).unwrap();
        db.record_scan(&rec("s2", 200, true)).unwrap();
        let last = db.last_scan().unwrap().unwrap();
        assert_eq!(last.session_id, "s1");
        assert_eq!(last.rules.len(), 1);
    }

    #[test]
    fn retention_prune_and_clear_cascade() {
        let mut db = Database::open_in_memory().unwrap();
        db.record_cleanup(&cleanup("old", 1_000, false), &[item("a", "recycled")])
            .unwrap();
        db.record_cleanup(&cleanup("new", 10_000_000, false), &[item("b", "recycled")])
            .unwrap();
        assert_eq!(db.prune(0, 20_000_000).unwrap(), 0, "0 = keep everything");
        assert_eq!(db.prune(30, 10_000_100).unwrap(), 1);
        assert_eq!(db.list_cleanups(10, 0).unwrap().len(), 1);
        assert!(
            db.cleanup_items("old").unwrap().is_empty(),
            "items cascade with their session"
        );
        db.add_exclusion("x", "file").unwrap();
        db.clear_history().unwrap();
        assert!(db.list_cleanups(10, 0).unwrap().is_empty());
        assert_eq!(
            db.list_exclusions().unwrap().len(),
            1,
            "exclusions survive clearing history"
        );
    }

    #[test]
    fn corrupt_database_is_quarantined_and_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("h.sqlite");
        std::fs::write(
            &p,
            b"this is definitely not an sqlite database, just garbage bytes ......",
        )
        .unwrap();
        let db = Database::open(&p).unwrap();
        assert!(db.was_recovered());
        db.set_setting("a", "b").unwrap();
        let quarantined: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".corrupt-"))
            .collect();
        assert_eq!(
            quarantined.len(),
            1,
            "the damaged file is kept for diagnostics"
        );
    }

    #[cfg(unix)]
    #[test]
    fn database_file_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("sub/h.sqlite");
        let _db = Database::open(&p).unwrap();
        assert_eq!(
            std::fs::metadata(&p).unwrap().permissions().mode() & 0o077,
            0
        );
    }
}
