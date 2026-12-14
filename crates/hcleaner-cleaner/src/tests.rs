//! Cleanup tests. They run only against synthetic fixtures inside temp directories and a
//! mock Recycle Bin: no real user data and no real Recycle Bin are ever touched.

use super::*;
use hcleaner_core::{CancelToken, ScanItem};
use hcleaner_platform::PathResolver;
use hcleaner_rules::{Rule, builtin_rules};
use hcleaner_safety::{ExclusionSet, PathCmp, RejectReason, SafetyPolicy, canonical};
use hcleaner_scanner::{ScanConfig, ScanReport, Scanner};
use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

/// A fake Recycle Bin that moves entries into a folder inside the fixture.
struct MockRecycler {
    bin: PathBuf,
    fail_names: Mutex<HashSet<String>>,
    fail_message: String,
    available: AtomicBool,
    calls: AtomicUsize,
    cancel_after: Option<(usize, CancelToken)>,
}

impl MockRecycler {
    fn new(bin: PathBuf) -> Self {
        fs::create_dir_all(&bin).unwrap();
        Self {
            bin,
            fail_names: Mutex::new(HashSet::new()),
            fail_message:
                "The process cannot access the file because it is being used by another process."
                    .into(),
            available: AtomicBool::new(true),
            calls: AtomicUsize::new(0),
            cancel_after: None,
        }
    }
    fn binned(&self) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(&self.bin)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }
}

impl Recycler for MockRecycler {
    fn available_for(&self, _: &Path) -> bool {
        self.available.load(Ordering::Relaxed)
    }
    fn recycle(&self, path: &Path) -> Result<(), String> {
        let n = self.calls.fetch_add(1, Ordering::Relaxed) + 1;
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if self.fail_names.lock().unwrap().contains(&name) {
            return Err(self.fail_message.clone());
        }
        fs::rename(path, self.bin.join(&name)).map_err(|e| e.to_string())?;
        if let Some((after, tok)) = &self.cancel_after
            && n >= *after
        {
            tok.cancel();
        }
        Ok(())
    }
}

struct Fx {
    _tmp: tempfile::TempDir,
    base: PathBuf,
    resolver: PathResolver,
    policy: SafetyPolicy,
    excl: ExclusionSet,
    rules: Vec<Rule>,
}

fn fx() -> Fx {
    let tmp = tempfile::tempdir().unwrap();
    let root = canonical(tmp.path()).unwrap();
    let base = root.join("Temp");
    fs::create_dir_all(&base).unwrap();
    let mut rule = builtin_rules()
        .unwrap()
        .into_iter()
        .find(|r| r.id == "win.user_temp")
        .unwrap();
    rule.os = vec![ScanConfig::current_os().into()];
    Fx {
        resolver: PathResolver::new().with("TEMP", &base),
        policy: SafetyPolicy::new(PathCmp::native(), vec![]),
        excl: ExclusionSet::native(),
        rules: vec![rule],
        base,
        _tmp: tmp,
    }
}

fn set_old(path: &Path, days: u64) {
    let t = SystemTime::now() - Duration::from_secs(days * 86_400);
    let mut o = OpenOptions::new();
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        o.access_mode(0x0100)
            .share_mode(7)
            .custom_flags(0x0200_0000);
    }
    #[cfg(not(windows))]
    {
        o.read(true);
    }
    o.open(path).unwrap().set_modified(t).unwrap();
}

fn age_tree(path: &Path) {
    if path.is_dir() {
        for e in fs::read_dir(path).unwrap() {
            age_tree(&e.unwrap().path());
        }
    }
    set_old(path, 30);
}

fn populate(f: &Fx) {
    fs::write(f.base.join("a.tmp"), vec![1u8; 100]).unwrap();
    fs::write(f.base.join("b.tmp"), vec![2u8; 200]).unwrap();
    fs::create_dir_all(f.base.join("cache/inner")).unwrap();
    fs::write(f.base.join("cache/x.bin"), vec![3u8; 300]).unwrap();
    fs::write(f.base.join("cache/inner/y.bin"), vec![4u8; 400]).unwrap();
    for e in fs::read_dir(&f.base).unwrap() {
        age_tree(&e.unwrap().path());
    }
}

fn scan(f: &Fx) -> ScanReport {
    let s = Scanner {
        rules: &f.rules,
        resolver: &f.resolver,
        policy: &f.policy,
        exclusions: &f.excl,
        config: ScanConfig::default(),
    };
    s.scan(&CancelToken::new(), &|_| {})
}

fn ids(items: &[ScanItem]) -> Vec<String> {
    items.iter().map(|i| i.id.clone()).collect()
}

fn free(_: &Path) -> Option<u64> {
    Some(0)
}

fn run(f: &Fx, plan: &CleanupPlan, rec: &dyn Recycler, cancel: &CancelToken) -> CleanupResult {
    let confirmed = plan.confirm(plan.hash()).unwrap();
    let ctx = ExecContext {
        policy: &f.policy,
        exclusions: &f.excl,
        recycler: rec,
        cancel,
        free_space: &free,
    };
    execute(&confirmed, &ctx, &|_| {})
}

fn name(r: &ItemResult) -> String {
    r.path.file_name().unwrap().to_string_lossy().into_owned()
}

fn bin_for(f: &Fx) -> MockRecycler {
    MockRecycler::new(f.base.parent().unwrap().join("RecycleBin"))
}

#[test]
fn full_workflow_scan_preview_confirm_recycle() {
    let f = fx();
    populate(&f);
    let report = scan(&f);
    assert_eq!(report.items.len(), 3);

    let plan = CleanupPlan::build(&report.items, &ids(&report.items), false).unwrap();
    assert_eq!(plan.totals().items, 3);
    assert_eq!(plan.totals().logical_bytes, 1000);
    assert_eq!(plan.totals().files, 4);

    let bin = bin_for(&f);
    let res = run(&f, &plan, &bin, &CancelToken::new());
    assert_eq!(res.totals.recycled_items, 3);
    assert_eq!(res.totals.recycled_bytes, 1000);
    assert_eq!(res.totals.recycled_files, 4);
    assert_eq!(res.totals.failed_items + res.totals.skipped_items, 0);
    assert!(res.items.iter().all(|i| i.outcome == ItemOutcome::Recycled));
    assert_eq!(bin.binned(), vec!["a.tmp", "b.tmp", "cache"]);
    assert_eq!(
        fs::read_dir(&f.base).unwrap().count(),
        0,
        "scan root is empty but still exists"
    );
    assert!(f.base.exists());
    assert_eq!(res.free_space.len(), 1);
}

#[test]
fn dry_run_touches_nothing() {
    let f = fx();
    populate(&f);
    let report = scan(&f);
    let plan = CleanupPlan::build(&report.items, &ids(&report.items), true).unwrap();
    let bin = bin_for(&f);
    let res = run(&f, &plan, &bin, &CancelToken::new());
    assert!(res.dry_run);
    assert_eq!(res.totals.would_recycle_items, 3);
    assert_eq!(res.totals.recycled_items, 0);
    assert_eq!(bin.calls.load(Ordering::Relaxed), 0);
    assert_eq!(fs::read_dir(&f.base).unwrap().count(), 3);
    assert!(
        res.free_space
            .iter()
            .all(|c| c.before.is_none() && c.after.is_none())
    );
}

#[test]
fn plan_building_rejects_bad_selections() {
    let f = fx();
    populate(&f);
    let report = scan(&f);
    assert_eq!(
        CleanupPlan::build(&report.items, &[], false).unwrap_err(),
        PlanError::EmptySelection
    );
    assert!(matches!(
        CleanupPlan::build(&report.items, &["C:\\Windows".to_string()], false),
        Err(PlanError::UnknownItem(_))
    ));
    let mut protected = report.items.clone();
    protected[0].risk = hcleaner_core::RiskLevel::Protected;
    let id = protected[0].id.clone();
    assert_eq!(
        CleanupPlan::build(&protected, std::slice::from_ref(&id), false).unwrap_err(),
        PlanError::ProtectedItem(id)
    );
    let id = report.items[0].id.clone();
    let plan = CleanupPlan::build(&report.items, &[id.clone(), id], false).unwrap();
    assert_eq!(plan.items().len(), 1, "duplicates are collapsed");
}

#[test]
fn confirmation_must_match_the_previewed_plan() {
    let f = fx();
    populate(&f);
    let report = scan(&f);
    let a = CleanupPlan::build(&report.items, &ids(&report.items[..1]), false).unwrap();
    let b = CleanupPlan::build(&report.items, &ids(&report.items), false).unwrap();
    assert_ne!(a.hash(), b.hash());
    assert!(a.confirm(b.hash()).is_err());
    assert!(a.confirm("").is_err());
    assert!(a.confirm(a.hash()).is_ok());
}

#[test]
fn nested_selection_keeps_only_the_outer_item() {
    let f = fx();
    populate(&f);
    let report = scan(&f);
    let mut items = report.items.clone();
    let cache = items
        .iter()
        .find(|i| i.path.ends_with("cache"))
        .unwrap()
        .clone();
    let mut inner = cache.clone();
    inner.id = "forged".into();
    inner.real_path = cache.real_path.join("inner");
    items.push(inner);
    let plan =
        CleanupPlan::build(&items, &["forged".to_string(), cache.id.clone()], false).unwrap();
    assert_eq!(plan.items().len(), 1);
    assert_eq!(plan.items()[0].id, cache.id);
}

#[test]
fn file_changed_after_preview_is_skipped_and_left_alone() {
    let f = fx();
    populate(&f);
    let report = scan(&f);
    let plan = CleanupPlan::build(&report.items, &ids(&report.items), false).unwrap();
    std::thread::sleep(Duration::from_millis(20));
    fs::write(f.base.join("a.tmp"), b"user just saved new work here").unwrap();
    fs::write(f.base.join("cache/inner/new.bin"), b"fresh").unwrap();

    let bin = bin_for(&f);
    let res = run(&f, &plan, &bin, &CancelToken::new());
    let by = |n: &str| {
        res.items
            .iter()
            .find(|i| name(i) == n)
            .unwrap()
            .outcome
            .clone()
    };
    assert_eq!(
        by("a.tmp"),
        ItemOutcome::Skipped(RejectReason::IdentityChanged)
    );
    assert_eq!(
        by("cache"),
        ItemOutcome::Skipped(RejectReason::StructureChanged)
    );
    assert_eq!(by("b.tmp"), ItemOutcome::Recycled);
    assert_eq!(bin.binned(), vec!["b.tmp"]);
    assert_eq!(
        fs::read(f.base.join("a.tmp")).unwrap(),
        b"user just saved new work here"
    );
}

#[test]
fn item_removed_by_someone_else_is_reported_not_found() {
    let f = fx();
    populate(&f);
    let report = scan(&f);
    let plan = CleanupPlan::build(&report.items, &ids(&report.items), false).unwrap();
    fs::remove_file(f.base.join("b.tmp")).unwrap();
    let bin = bin_for(&f);
    let res = run(&f, &plan, &bin, &CancelToken::new());
    let b = res.items.iter().find(|i| name(i) == "b.tmp").unwrap();
    assert_eq!(b.outcome, ItemOutcome::Skipped(RejectReason::NotFound));
    assert_eq!(res.totals.recycled_items, 2);
}

#[test]
fn exclusion_added_between_preview_and_cleanup_is_honored() {
    let mut f = fx();
    populate(&f);
    let report = scan(&f);
    let plan = CleanupPlan::build(&report.items, &ids(&report.items), false).unwrap();
    f.excl.add(f.base.join("a.tmp"));
    let bin = bin_for(&f);
    let res = run(&f, &plan, &bin, &CancelToken::new());
    let a = res.items.iter().find(|i| name(i) == "a.tmp").unwrap();
    assert_eq!(a.outcome, ItemOutcome::Skipped(RejectReason::Excluded));
    assert!(f.base.join("a.tmp").exists());
}

#[test]
fn locked_file_fails_without_any_fallback_deletion() {
    let f = fx();
    populate(&f);
    let report = scan(&f);
    let plan = CleanupPlan::build(&report.items, &ids(&report.items), false).unwrap();
    let bin = bin_for(&f);
    bin.fail_names.lock().unwrap().insert("a.tmp".into());
    let res = run(&f, &plan, &bin, &CancelToken::new());
    let a = res.items.iter().find(|i| name(i) == "a.tmp").unwrap();
    assert!(matches!(&a.outcome, ItemOutcome::Failed(m) if m.contains("another process")));
    assert!(
        f.base.join("a.tmp").exists(),
        "a failed item must stay on disk"
    );
    assert_eq!(res.totals.failed_items, 1);
    assert_eq!(res.totals.recycled_items, 2);
}

#[test]
fn disk_full_or_bin_error_leaves_items_in_place() {
    let f = fx();
    populate(&f);
    let report = scan(&f);
    let plan = CleanupPlan::build(&report.items, &ids(&report.items), false).unwrap();
    let mut bin = bin_for(&f);
    bin.fail_message = "There is not enough space on the disk.".into();
    for n in ["a.tmp", "b.tmp", "cache"] {
        bin.fail_names.lock().unwrap().insert(n.into());
    }
    let res = run(&f, &plan, &bin, &CancelToken::new());
    assert_eq!(res.totals.failed_items, 3);
    assert_eq!(fs::read_dir(&f.base).unwrap().count(), 3);
}

#[test]
fn unavailable_recycle_bin_skips_everything() {
    let f = fx();
    populate(&f);
    let report = scan(&f);
    let plan = CleanupPlan::build(&report.items, &ids(&report.items), false).unwrap();
    let bin = bin_for(&f);
    bin.available.store(false, Ordering::Relaxed);
    let res = run(&f, &plan, &bin, &CancelToken::new());
    assert!(
        res.items
            .iter()
            .all(|i| i.outcome == ItemOutcome::Skipped(RejectReason::RecycleBinUnavailable))
    );
    assert_eq!(bin.calls.load(Ordering::Relaxed), 0);
    assert_eq!(fs::read_dir(&f.base).unwrap().count(), 3);
}

#[test]
fn cancelled_cleanup_stops_cleanly_and_reports_the_rest() {
    let f = fx();
    populate(&f);
    let report = scan(&f);
    let plan = CleanupPlan::build(&report.items, &ids(&report.items), false).unwrap();
    let cancel = CancelToken::new();
    let mut bin = bin_for(&f);
    bin.cancel_after = Some((1, cancel.clone()));
    let res = run(&f, &plan, &bin, &cancel);
    assert!(res.cancelled);
    assert_eq!(res.totals.recycled_items, 1);
    assert_eq!(res.totals.cancelled_items, 2);
    assert_eq!(fs::read_dir(&f.base).unwrap().count(), 2);
}

#[test]
fn forged_item_outside_its_root_is_refused_and_victim_survives() {
    let f = fx();
    populate(&f);
    let outside = tempfile::tempdir().unwrap();
    let victim = canonical(outside.path()).unwrap().join("precious.docx");
    fs::write(&victim, b"do not delete").unwrap();
    let report = scan(&f);
    let mut forged = report.items[0].clone();
    forged.id = "forged".into();
    forged.path = victim.clone();
    forged.real_path = victim.clone();
    let plan = CleanupPlan::build(&[forged], &["forged".to_string()], false).unwrap();
    let bin = bin_for(&f);
    let res = run(&f, &plan, &bin, &CancelToken::new());
    assert!(matches!(&res.items[0].outcome, ItemOutcome::Skipped(_)));
    assert!(victim.exists());
    assert_eq!(bin.calls.load(Ordering::Relaxed), 0);
}

#[test]
fn protected_policy_applies_even_if_policy_tightened_after_scan() {
    let mut f = fx();
    populate(&f);
    let report = scan(&f);
    let plan = CleanupPlan::build(&report.items, &ids(&report.items), false).unwrap();
    f.policy = SafetyPolicy::new(PathCmp::native(), vec![f.base.clone()]);
    let bin = bin_for(&f);
    let res = run(&f, &plan, &bin, &CancelToken::new());
    assert!(
        res.items
            .iter()
            .all(|i| i.outcome == ItemOutcome::Skipped(RejectReason::Protected))
    );
    assert_eq!(fs::read_dir(&f.base).unwrap().count(), 3);
}

#[cfg(unix)]
#[test]
fn directory_swapped_for_a_symlink_is_refused() {
    let f = fx();
    populate(&f);
    let report = scan(&f);
    let plan = CleanupPlan::build(&report.items, &ids(&report.items), false).unwrap();
    let outside = tempfile::tempdir().unwrap();
    let target = canonical(outside.path()).unwrap();
    fs::write(target.join("keep.txt"), b"keep").unwrap();
    fs::remove_dir_all(f.base.join("cache")).unwrap();
    std::os::unix::fs::symlink(&target, f.base.join("cache")).unwrap();
    let bin = bin_for(&f);
    let res = run(&f, &plan, &bin, &CancelToken::new());
    let c = res.items.iter().find(|i| name(i) == "cache").unwrap();
    assert_eq!(c.outcome, ItemOutcome::Skipped(RejectReason::ReparsePoint));
    assert!(target.join("keep.txt").exists());
}

#[test]
fn review_required_items_are_never_selected_by_default() {
    let rules = builtin_rules().unwrap();
    assert!(
        rules
            .iter()
            .filter(|r| r.risk != hcleaner_core::RiskLevel::Safe)
            .all(|r| !r.default_selected)
    );
    let f = fx();
    populate(&f);
    let report = scan(&f);
    assert!(
        report
            .items
            .iter()
            .all(|i| i.selected_by_default == (i.risk == hcleaner_core::RiskLevel::Safe))
    );
}
