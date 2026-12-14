//! Rule-driven scanner. **Scanning never modifies anything**: it only lists directories,
//! reads metadata and (for the duplicate finder) file contents, and resolves canonical paths.

pub mod duplicates;

use hcleaner_core::{CancelToken, ScanItem, new_id, now_unix};
use hcleaner_platform::{PathResolver, fsmeta};
use hcleaner_rules::Rule;
use hcleaner_safety::{
    Blocker, ExclusionSet, Guard, SafetyPolicy, canonical, fingerprint_from_measure, measure_tree,
};
use rayon::prelude::*;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

const NS_PER_DAY: i64 = 86_400 * 1_000_000_000;

#[derive(Debug, Clone)]
pub struct ScanConfig {
    /// Operating system label rules are matched against (`windows`, `linux`, `macos`).
    pub os: String,
    /// Worker threads used to measure entries.
    pub workers: usize,
    /// Global minimum age; the effective minimum is `max(rule, this)`. 0 = rule value only.
    pub min_age_days_override: u32,
    /// Items smaller than this are not offered.
    pub min_size_bytes: u64,
    /// Lower-case names of the running processes; rules blocked by one of them are skipped.
    pub running_processes: Vec<String>,
}

impl ScanConfig {
    pub fn current_os() -> &'static str {
        std::env::consts::OS
    }
}

impl Default for ScanConfig {
    fn default() -> Self {
        Self {
            os: Self::current_os().into(),
            workers: 2,
            min_age_days_override: 0,
            min_size_bytes: 0,
            running_processes: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Skipped {
    pub too_new: u64,
    pub excluded: u64,
    pub reparse_point: u64,
    pub cloud_placeholder: u64,
    pub protected: u64,
    pub too_small: u64,
    /// Entries inside offered items that could not be read (e.g. access denied).
    pub unreadable_entries: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleStatus {
    Scanned,
    UnsupportedOs,
    NotDetected,
    RootMissing,
    RootRejected,
    /// The program that owns the data is running; the user is asked to close it first.
    AppRunning,
}

impl RuleStatus {
    pub fn code(&self) -> &'static str {
        match self {
            RuleStatus::Scanned => "scanned",
            RuleStatus::UnsupportedOs => "unsupported_os",
            RuleStatus::NotDetected => "not_detected",
            RuleStatus::RootMissing => "root_missing",
            RuleStatus::RootRejected => "root_rejected",
            RuleStatus::AppRunning => "app_running",
        }
    }
}

#[derive(Debug, Clone)]
pub struct RuleSummary {
    pub rule_id: String,
    pub status: RuleStatus,
    pub items: u64,
    pub logical_bytes: u64,
    pub size_on_disk: u64,
    pub skipped: Skipped,
}

#[derive(Debug, Clone)]
pub struct ScanWarning {
    pub rule_id: String,
    pub code: &'static str,
    pub path: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct ScanReport {
    pub session_id: String,
    pub started_unix: i64,
    pub duration_ms: u64,
    pub cancelled: bool,
    pub entries_examined: u64,
    pub items: Vec<ScanItem>,
    pub rules: Vec<RuleSummary>,
    pub warnings: Vec<ScanWarning>,
}

#[derive(Debug, Clone, Default)]
pub struct ScanProgress {
    pub entries_examined: u64,
    pub items_found: u64,
    pub bytes_found: u64,
    pub rules_done: u64,
    pub rules_total: u64,
}

struct Counters {
    entries: AtomicU64,
    items: AtomicU64,
    bytes: AtomicU64,
    rules_done: AtomicU64,
    rules_total: u64,
    last_emit_ms: AtomicU64,
    start: Instant,
}

impl Counters {
    fn snapshot(&self) -> ScanProgress {
        ScanProgress {
            entries_examined: self.entries.load(Ordering::Relaxed),
            items_found: self.items.load(Ordering::Relaxed),
            bytes_found: self.bytes.load(Ordering::Relaxed),
            rules_done: self.rules_done.load(Ordering::Relaxed),
            rules_total: self.rules_total,
        }
    }

    /// Emits at most one event per 100 ms, whichever worker gets there first.
    fn maybe_emit(&self, cb: &(dyn Fn(ScanProgress) + Sync), force: bool) {
        let now = self.start.elapsed().as_millis() as u64 + 1;
        let last = self.last_emit_ms.load(Ordering::Relaxed);
        // The very first event goes out immediately (last == 0), then one per 100 ms.
        if force
            || ((last == 0 || now.saturating_sub(last) >= 100)
                && self
                    .last_emit_ms
                    .compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed)
                    .is_ok())
        {
            cb(self.snapshot());
        }
    }
}

pub struct Scanner<'a> {
    pub rules: &'a [Rule],
    pub resolver: &'a PathResolver,
    pub policy: &'a SafetyPolicy,
    pub exclusions: &'a ExclusionSet,
    pub config: ScanConfig,
}

enum Child {
    Item(Box<ScanItem>, u64),
    Skip(SkipKind),
    Stop,
}

enum SkipKind {
    TooNew,
    TooSmall,
    Excluded,
    Reparse,
    Cloud,
    Protected,
    Ignored,
}

impl Scanner<'_> {
    /// Runs the scan. Items come back sorted by size (largest first) with backend ids.
    pub fn scan(
        &self,
        cancel: &CancelToken,
        on_progress: &(dyn Fn(ScanProgress) + Sync),
    ) -> ScanReport {
        let started = Instant::now();
        let started_unix = now_unix();
        let session_id = new_id("s");
        let active: Vec<&Rule> = self.rules.iter().collect();
        let counters = Counters {
            entries: AtomicU64::new(0),
            items: AtomicU64::new(0),
            bytes: AtomicU64::new(0),
            rules_done: AtomicU64::new(0),
            rules_total: active.len() as u64,
            last_emit_ms: AtomicU64::new(0),
            start: started,
        };

        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(self.config.workers.max(1))
            .thread_name(|i| format!("hcleaner-scan-{i}"))
            .build();
        let run = || -> Vec<(RuleSummary, Vec<ScanItem>, Vec<ScanWarning>)> {
            active
                .par_iter()
                .map(|rule| {
                    let out = self.scan_rule(rule, cancel, &counters, on_progress);
                    counters.rules_done.fetch_add(1, Ordering::Relaxed);
                    counters.maybe_emit(on_progress, true);
                    out
                })
                .collect()
        };
        let results = match pool {
            Ok(p) => p.install(run),
            Err(_) => run(),
        };

        let mut items = Vec::new();
        let mut rules = Vec::new();
        let mut warnings = Vec::new();
        for (summary, its, warns) in results {
            rules.push(summary);
            items.extend(its);
            warnings.extend(warns);
        }
        items.sort_by(|a, b| {
            b.logical_bytes
                .cmp(&a.logical_bytes)
                .then_with(|| a.path.cmp(&b.path))
        });
        for (i, it) in items.iter_mut().enumerate() {
            it.id = format!("{session_id}-{}", i + 1);
        }

        ScanReport {
            session_id,
            started_unix,
            duration_ms: started.elapsed().as_millis() as u64,
            cancelled: cancel.is_cancelled(),
            entries_examined: counters.entries.load(Ordering::Relaxed),
            items,
            rules,
            warnings,
        }
    }

    fn scan_rule(
        &self,
        rule: &Rule,
        cancel: &CancelToken,
        counters: &Counters,
        cb: &(dyn Fn(ScanProgress) + Sync),
    ) -> (RuleSummary, Vec<ScanItem>, Vec<ScanWarning>) {
        let mut summary = RuleSummary {
            rule_id: rule.id.clone(),
            status: RuleStatus::Scanned,
            items: 0,
            logical_bytes: 0,
            size_on_disk: 0,
            skipped: Skipped::default(),
        };
        let mut items = Vec::new();
        let mut warnings = Vec::new();

        if !rule.supports_os(&self.config.os) {
            summary.status = RuleStatus::UnsupportedOs;
            return (summary, items, warnings);
        }
        if !rule.detected(self.resolver) {
            summary.status = RuleStatus::NotDetected;
            return (summary, items, warnings);
        }

        if rule.blocked_by_processes.iter().any(|p| {
            self.config
                .running_processes
                .iter()
                .any(|r| r.eq_ignore_ascii_case(p))
        }) {
            summary.status = RuleStatus::AppRunning;
            return (summary, items, warnings);
        }

        let roots = rule.resolved_roots(self.resolver);
        let mut any_root = false;
        for root in roots {
            if cancel.is_cancelled() {
                break;
            }
            let Ok(meta) = fs::symlink_metadata(&root) else {
                continue;
            };
            if !meta.is_dir() || fsmeta::is_link_or_reparse(&meta) {
                warnings.push(ScanWarning {
                    rule_id: rule.id.clone(),
                    code: "root_is_link_or_not_a_directory",
                    path: Some(root),
                });
                summary.status = RuleStatus::RootRejected;
                continue;
            }
            let Ok(real_root) = canonical(&root) else {
                continue;
            };
            if self.policy.check(&real_root).is_err() {
                warnings.push(ScanWarning {
                    rule_id: rule.id.clone(),
                    code: "root_is_protected",
                    path: Some(real_root),
                });
                summary.status = RuleStatus::RootRejected;
                continue;
            }
            any_root = true;

            let Ok(rd) = fs::read_dir(&real_root) else {
                warnings.push(ScanWarning {
                    rule_id: rule.id.clone(),
                    code: "root_unreadable",
                    path: Some(real_root),
                });
                continue;
            };
            let children: Vec<PathBuf> = rd.filter_map(|e| e.ok()).map(|e| e.path()).collect();
            let outcomes: Vec<Child> = children
                .par_iter()
                .map(|child| self.process_child(rule, &real_root, child, cancel, counters, cb))
                .collect();

            for o in outcomes {
                match o {
                    Child::Item(it, unreadable) => {
                        summary.skipped.unreadable_entries += unreadable;
                        summary.items += 1;
                        summary.logical_bytes += it.logical_bytes;
                        summary.size_on_disk += it.size_on_disk;
                        items.push(*it);
                    }
                    Child::Skip(k) => match k {
                        SkipKind::TooNew => summary.skipped.too_new += 1,
                        SkipKind::TooSmall => summary.skipped.too_small += 1,
                        SkipKind::Excluded => summary.skipped.excluded += 1,
                        SkipKind::Reparse => summary.skipped.reparse_point += 1,
                        SkipKind::Cloud => summary.skipped.cloud_placeholder += 1,
                        SkipKind::Protected => summary.skipped.protected += 1,
                        SkipKind::Ignored => {}
                    },
                    Child::Stop => {}
                }
            }
        }
        if !any_root && summary.status == RuleStatus::Scanned {
            summary.status = RuleStatus::RootMissing;
        }
        (summary, items, warnings)
    }

    fn process_child(
        &self,
        rule: &Rule,
        real_root: &Path,
        child: &Path,
        cancel: &CancelToken,
        counters: &Counters,
        cb: &(dyn Fn(ScanProgress) + Sync),
    ) -> Child {
        if cancel.is_cancelled() {
            return Child::Stop;
        }
        let name = child
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if !rule.name_allowed(&name) {
            return Child::Skip(SkipKind::Ignored);
        }
        let Ok(meta) = fs::symlink_metadata(child) else {
            return Child::Skip(SkipKind::Ignored);
        };
        counters.entries.fetch_add(1, Ordering::Relaxed);
        counters.maybe_emit(cb, false);

        if fsmeta::is_link_or_reparse(&meta) {
            return Child::Skip(SkipKind::Reparse);
        }
        if fsmeta::is_cloud_placeholder(&meta) {
            return Child::Skip(SkipKind::Cloud);
        }
        if self.exclusions.covers(child) {
            return Child::Skip(SkipKind::Excluded);
        }
        let Ok(real) = canonical(child) else {
            return Child::Skip(SkipKind::Ignored);
        };
        if self.policy.check(&real).is_err() {
            return Child::Skip(SkipKind::Protected);
        }

        let guard = Guard {
            policy: self.policy,
            exclusions: self.exclusions,
        };
        let mut tick = || {
            counters.entries.fetch_add(1, Ordering::Relaxed);
            counters.maybe_emit(cb, false);
        };
        let m = measure_tree(child, &meta, &guard, cancel, &mut tick);
        match m.blocker {
            Some(Blocker::Cancelled) => return Child::Stop,
            Some(Blocker::ReparsePoint) => return Child::Skip(SkipKind::Reparse),
            Some(Blocker::CloudPlaceholder) => return Child::Skip(SkipKind::Cloud),
            Some(Blocker::Excluded) => return Child::Skip(SkipKind::Excluded),
            Some(Blocker::ProtectedName) => return Child::Skip(SkipKind::Protected),
            None => {}
        }
        let fp = fingerprint_from_measure(&meta, &m);

        // Age: the newest change anywhere inside the entry must be old enough.
        let min_days = i64::from(rule.min_age_days.max(self.config.min_age_days_override));
        let now_ns = fsmeta::system_time_ns(std::time::SystemTime::now());
        if fp.newest_modified_ns > now_ns - min_days * NS_PER_DAY {
            return Child::Skip(SkipKind::TooNew);
        }
        if fp.logical_bytes < self.config.min_size_bytes {
            return Child::Skip(SkipKind::TooSmall);
        }
        if meta.is_dir() && fp.file_count == 0 {
            return Child::Skip(SkipKind::Ignored); // empty folders have nothing to reclaim
        }

        counters.items.fetch_add(1, Ordering::Relaxed);
        counters
            .bytes
            .fetch_add(fp.logical_bytes, Ordering::Relaxed);
        let unreadable = m.unreadable;
        Child::Item(
            Box::new(ScanItem {
                id: String::new(), // assigned after sorting
                rule_id: rule.id.clone(),
                category: rule.category,
                application: rule.application.clone(),
                path: child.to_path_buf(),
                real_path: real,
                root: real_root.to_path_buf(),
                kind: fp.kind,
                logical_bytes: fp.logical_bytes,
                size_on_disk: m.on_disk,
                file_count: fp.file_count,
                modified_unix: fp.newest_modified_ns.div_euclid(1_000_000_000),
                risk: rule.risk,
                selected_by_default: rule.default_selected
                    && rule.risk == hcleaner_core::RiskLevel::Safe,
                regenerates: rule.regenerates,
                fingerprint: fp,
            }),
            unreadable,
        )
    }
}

#[cfg(test)]
mod tests;
