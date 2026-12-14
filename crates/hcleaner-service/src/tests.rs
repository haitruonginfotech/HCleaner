//! Service-level tests: the whole scan -> preview -> confirm -> recycle -> history workflow
//! against synthetic fixtures in a temp dir and a mock Recycle Bin. Nothing real is touched.

use super::*;
use hcleaner_rules::builtin_rules;
use hcleaner_safety::{PathCmp, canonical};
use std::fs::{self, OpenOptions};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

struct MockBin {
    dir: PathBuf,
    fail: Mutex<Vec<String>>,
}

impl Recycler for MockBin {
    fn available_for(&self, _: &Path) -> bool {
        true
    }
    fn recycle(&self, path: &Path) -> std::result::Result<(), String> {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if self.fail.lock().unwrap().contains(&name) {
            return Err("locked by another process".into());
        }
        fs::rename(path, self.dir.join(name)).map_err(|e| e.to_string())
    }
}

struct Env {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    temp: PathBuf,
    bin: PathBuf,
    data: PathBuf,
    svc: AppService,
}

fn options(root: &Path, temp: &Path, bin: &Path, data: &Path) -> ServiceOptions {
    let mut rule = builtin_rules()
        .unwrap()
        .into_iter()
        .find(|r| r.id == "win.user_temp")
        .unwrap();
    rule.os = vec![ScanConfig::current_os().into()];
    ServiceOptions {
        data_dir: data.to_path_buf(),
        resolver: PathResolver::new()
            .with("TEMP", temp)
            .with("USERPROFILE", root),
        os: ScanConfig::current_os().into(),
        recycler: Box::new(MockBin {
            dir: bin.to_path_buf(),
            fail: Mutex::new(vec![]),
        }),
        rules: Some(vec![rule]),
        running_processes: Some(vec![]),
        startup: None,
        apps: None,
        tools: None,
        usage: None,
        drivers: None,
        icons: None,
        policy: Some(SafetyPolicy::new(PathCmp::native(), vec![])),
    }
}

use hcleaner_platform::PathResolver;
use hcleaner_scanner::ScanConfig;

fn set_old(path: &Path) {
    let t = SystemTime::now() - Duration::from_secs(30 * 86_400);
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

fn age(path: &Path) {
    if path.is_dir() {
        for e in fs::read_dir(path).unwrap() {
            age(&e.unwrap().path());
        }
    }
    set_old(path);
}

fn env() -> Env {
    let tmp = tempfile::tempdir().unwrap();
    let root = canonical(tmp.path()).unwrap();
    let temp = root.join("Temp");
    let bin = root.join("Bin");
    let data = root.join("Data");
    fs::create_dir_all(&temp).unwrap();
    fs::create_dir_all(&bin).unwrap();
    fs::write(temp.join("a.tmp"), vec![1u8; 100]).unwrap();
    fs::write(temp.join("b.tmp"), vec![2u8; 200]).unwrap();
    fs::create_dir_all(temp.join("cache")).unwrap();
    fs::write(temp.join("cache/x.bin"), vec![3u8; 300]).unwrap();
    for e in fs::read_dir(&temp).unwrap() {
        age(&e.unwrap().path());
    }
    let svc = AppService::new(options(&root, &temp, &bin, &data)).unwrap();
    Env {
        _tmp: tmp,
        root,
        temp,
        bin,
        data,
        svc,
    }
}

fn scan(e: &Env) -> ScanResultDto {
    e.svc.start_scan(&|_| {}).unwrap()
}

fn all_ids(r: &ScanResultDto) -> Vec<String> {
    r.items.iter().map(|i| i.id.clone()).collect()
}

fn binned(e: &Env) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(&e.bin)
        .unwrap()
        .map(|x| x.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

#[test]
fn full_workflow_scan_preview_confirm_cleanup_history() {
    let e = env();
    let r = scan(&e);
    assert_eq!(r.items.len(), 3);
    assert_eq!(r.totals.logical_bytes, 600);
    assert!(!r.cancelled);
    assert!(
        e.temp.join("a.tmp").exists(),
        "scanning must not change anything"
    );

    let plan = e.svc.preview_cleanup(&all_ids(&r), false).unwrap();
    assert_eq!(plan.total_items, 3);
    assert_eq!(plan.logical_bytes, 600);
    assert!(
        e.temp.join("a.tmp").exists(),
        "previewing must not change anything"
    );

    let res = e
        .svc
        .execute_cleanup(&plan.plan_id, &plan.token, &|_| {})
        .unwrap();
    assert_eq!(res.recycled_items, 3);
    assert_eq!(res.recycled_bytes, 600);
    assert_eq!(res.failed_items, 0);
    assert!(!e.temp.join("a.tmp").exists());
    assert!(!e.temp.join("cache").exists());
    assert!(e.temp.exists(), "the scan root itself is never removed");
    assert_eq!(binned(&e), vec!["a.tmp", "b.tmp", "cache"]);

    // History is saved locally and survives reopening the service.
    let h = e.svc.history(10, 0).unwrap();
    assert_eq!(h.len(), 1);
    assert_eq!(h[0].recycled_items, 3);
    assert!(!h[0].dry_run);
    drop(e.svc);
    let again = AppService::new(options(&e.root, &e.temp, &e.bin, &e.data)).unwrap();
    assert_eq!(again.history(10, 0).unwrap().len(), 1);
    assert_eq!(again.history_items(&h[0].id).unwrap().len(), 3);
}

#[test]
fn recycled_items_disappear_from_held_results() {
    let e = env();
    let r = scan(&e);
    let first = vec![r.items[0].id.clone()];
    let plan = e.svc.preview_cleanup(&first, false).unwrap();
    e.svc
        .execute_cleanup(&plan.plan_id, &plan.token, &|_| {})
        .unwrap();
    let left = e.svc.last_scan_result().unwrap();
    assert_eq!(left.items.len(), 2);
    assert!(left.items.iter().all(|i| i.id != first[0]));
    // A second preview of the already-cleaned item is rejected: ids are backend state.
    assert_eq!(
        e.svc.preview_cleanup(&first, false).unwrap_err().code,
        "unknown_item"
    );
}

#[test]
fn dry_run_changes_nothing_but_is_recorded() {
    let e = env();
    let r = scan(&e);
    let plan = e.svc.preview_cleanup(&all_ids(&r), true).unwrap();
    let res = e
        .svc
        .execute_cleanup(&plan.plan_id, &plan.token, &|_| {})
        .unwrap();
    assert!(res.dry_run);
    assert_eq!(res.recycled_items, 0);
    assert_eq!(res.would_recycle_items, 3);
    assert!(e.temp.join("a.tmp").exists() && e.temp.join("cache/x.bin").exists());
    assert!(binned(&e).is_empty());
    assert!(e.svc.history(10, 0).unwrap()[0].dry_run);
    assert_eq!(
        e.svc.last_scan_result().unwrap().items.len(),
        3,
        "dry run keeps every item"
    );
}

#[test]
fn wrong_token_and_unknown_plan_are_rejected_without_touching_files() {
    let e = env();
    let r = scan(&e);
    let plan = e.svc.preview_cleanup(&all_ids(&r), false).unwrap();
    assert_eq!(
        e.svc
            .execute_cleanup(&plan.plan_id, "forged", &|_| {})
            .unwrap_err()
            .code,
        "token_mismatch"
    );
    assert_eq!(
        e.svc
            .execute_cleanup("plan-nope", &plan.token, &|_| {})
            .unwrap_err()
            .code,
        "unknown_plan"
    );
    assert!(e.temp.join("a.tmp").exists());
    assert!(binned(&e).is_empty());
    // A discarded plan can no longer be executed.
    e.svc.discard_plan(&plan.plan_id);
    assert_eq!(
        e.svc
            .execute_cleanup(&plan.plan_id, &plan.token, &|_| {})
            .unwrap_err()
            .code,
        "unknown_plan"
    );
}

#[test]
fn preview_needs_a_scan_and_a_selection() {
    let e = env();
    assert_eq!(
        e.svc
            .preview_cleanup(&["x".into()], false)
            .unwrap_err()
            .code,
        "no_scan"
    );
    scan(&e);
    assert_eq!(
        e.svc.preview_cleanup(&[], false).unwrap_err().code,
        "empty_selection"
    );
    assert_eq!(
        e.svc
            .preview_cleanup(&["../../etc".into()], false)
            .unwrap_err()
            .code,
        "unknown_item"
    );
}

#[test]
fn file_changed_after_preview_is_skipped_not_deleted() {
    let e = env();
    let r = scan(&e);
    let plan = e.svc.preview_cleanup(&all_ids(&r), false).unwrap();
    fs::write(e.temp.join("a.tmp"), vec![9u8; 5000]).unwrap(); // changed since the preview
    let res = e
        .svc
        .execute_cleanup(&plan.plan_id, &plan.token, &|_| {})
        .unwrap();
    assert_eq!(res.skipped_items, 1);
    assert_eq!(res.recycled_items, 2);
    assert!(e.temp.join("a.tmp").exists(), "changed file survives");
    let skipped = res.items.iter().find(|i| i.outcome == "skipped").unwrap();
    assert!(skipped.reason.is_some());
}

#[test]
fn failed_recycle_is_reported_and_never_falls_back_to_deleting() {
    let tmp = tempfile::tempdir().unwrap();
    let root = canonical(tmp.path()).unwrap();
    let (temp, bin, data) = (root.join("Temp"), root.join("Bin"), root.join("Data"));
    fs::create_dir_all(&temp).unwrap();
    fs::create_dir_all(&bin).unwrap();
    fs::write(temp.join("locked.tmp"), b"data").unwrap();
    age(&temp.join("locked.tmp"));
    let mut o = options(&root, &temp, &bin, &data);
    o.recycler = Box::new(MockBin {
        dir: bin.clone(),
        fail: Mutex::new(vec!["locked.tmp".into()]),
    });
    let svc = AppService::new(o).unwrap();
    let r = svc.start_scan(&|_| {}).unwrap();
    let plan = svc.preview_cleanup(&all_ids(&r), false).unwrap();
    let res = svc
        .execute_cleanup(&plan.plan_id, &plan.token, &|_| {})
        .unwrap();
    assert_eq!(res.failed_items, 1);
    assert_eq!(res.recycled_items, 0);
    assert!(temp.join("locked.tmp").exists());
    assert_eq!(res.items[0].outcome, "failed");
    assert!(res.items[0].detail.as_deref().unwrap().contains("locked"));
}

#[test]
fn exclusions_hide_items_persist_and_protect() {
    let e = env();
    let r = scan(&e);
    let victim = r
        .items
        .iter()
        .find(|i| i.path.ends_with("a.tmp"))
        .unwrap()
        .id
        .clone();
    assert_eq!(
        e.svc.exclude_items(std::slice::from_ref(&victim)).unwrap(),
        vec![victim.clone()]
    );
    assert_eq!(e.svc.last_scan_result().unwrap().items.len(), 2);
    assert_eq!(e.svc.exclusions().unwrap().len(), 1);
    assert!(e.temp.join("a.tmp").exists());

    // A new scan, even after restarting the service, never offers the excluded file.
    drop(e.svc);
    let again = AppService::new(options(&e.root, &e.temp, &e.bin, &e.data)).unwrap();
    let r2 = again.start_scan(&|_| {}).unwrap();
    assert!(r2.items.iter().all(|i| !i.path.ends_with("a.tmp")));
    assert_eq!(r2.rules[0].skipped.excluded, 1);

    // Removing the exclusion offers it again.
    let path = again.exclusions().unwrap()[0].path.clone();
    again.remove_exclusion(&path).unwrap();
    assert_eq!(again.start_scan(&|_| {}).unwrap().items.len(), 3);
}

#[test]
fn manual_exclusion_requires_absolute_path() {
    let e = env();
    assert_eq!(
        e.svc.add_exclusion("relative\\path").unwrap_err().code,
        "invalid_path"
    );
    assert_eq!(
        e.svc.add_exclusion("C:\\..\\Windows").unwrap_err().code,
        "invalid_path"
    );
    let p = dto::display(&e.temp.join("cache"));
    e.svc.add_exclusion(&p).unwrap();
    assert_eq!(e.svc.exclusions().unwrap()[0].kind, "folder");
}

#[test]
fn item_path_only_resolves_backend_ids() {
    let e = env();
    let r = scan(&e);
    assert!(e.svc.item_path(&r.items[0].id).is_ok());
    assert_eq!(
        e.svc.item_path("C:\\Windows\\System32").unwrap_err().code,
        "unknown_item"
    );
}

#[test]
fn settings_round_trip_validate_and_fall_back() {
    let e = env();
    assert_eq!(e.svc.settings(), Settings::default());
    let s = Settings {
        theme: "dark".into(),
        language: "vi".into(),
        ..Settings::default()
    };
    e.svc.save_settings(s.clone()).unwrap();
    assert_eq!(e.svc.settings(), s);
    let bad = Settings {
        performance_profile: "turbo".into(),
        ..Settings::default()
    };
    assert_eq!(
        e.svc.save_settings(bad).unwrap_err().code,
        "invalid_settings"
    );
    assert_eq!(e.svc.settings(), s, "a rejected save changes nothing");
    assert_eq!(e.svc.reset_settings().unwrap(), Settings::default());
    assert_eq!(e.svc.settings(), Settings::default());
}

#[test]
fn history_paths_hide_the_profile_folder() {
    let e = env();
    let r = scan(&e);
    let plan = e.svc.preview_cleanup(&all_ids(&r), false).unwrap();
    let res = e
        .svc
        .execute_cleanup(&plan.plan_id, &plan.token, &|_| {})
        .unwrap();
    let rows = e.svc.history_items(&res.plan_id).unwrap();
    assert!(
        rows.iter()
            .all(|r| r.display_path.starts_with("%USERPROFILE%")),
        "{rows:?}"
    );
    assert!(
        rows.iter()
            .all(|r| !r.display_path.contains(e.root.to_string_lossy().as_ref()))
    );
}

#[test]
fn redact_helper_is_case_insensitive_and_exact() {
    assert_eq!(
        redact("C:\\Users\\Bob\\x", Some("c:\\users\\bob")),
        "%USERPROFILE%\\x"
    );
    assert_eq!(
        redact("D:\\other\\x", Some("C:\\Users\\Bob")),
        "D:\\other\\x"
    );
    assert_eq!(redact("C:\\x", None), "C:\\x");
}

#[test]
fn dashboard_reports_real_estimate_after_a_scan() {
    let e = env();
    assert!(e.svc.dashboard().unwrap().estimated_reclaimable.is_none());
    let r = scan(&e);
    let d = e.svc.dashboard().unwrap();
    assert_eq!(
        d.estimated_reclaimable.unwrap().logical_bytes,
        r.totals.estimated_reclaimable_bytes
    );
    assert!(d.last_cleanup.is_none());
    assert!(!d.disks.is_empty() || cfg!(not(windows)));
}

#[test]
fn cancel_when_idle_is_a_noop_and_busy_flag_resets() {
    let e = env();
    e.svc.cancel();
    assert!(!e.svc.is_busy());
    scan(&e);
    assert!(!e.svc.is_busy(), "the busy guard is released after a scan");
}

#[test]
fn clear_history_keeps_settings_and_exclusions() {
    let e = env();
    let r = scan(&e);
    let plan = e.svc.preview_cleanup(&all_ids(&r), true).unwrap();
    e.svc
        .execute_cleanup(&plan.plan_id, &plan.token, &|_| {})
        .unwrap();
    e.svc
        .add_exclusion(&dto::display(&e.temp.join("cache")))
        .unwrap();
    e.svc
        .save_settings(Settings {
            theme: "dark".into(),
            ..Settings::default()
        })
        .unwrap();
    e.svc.clear_history().unwrap();
    assert!(e.svc.history(10, 0).unwrap().is_empty());
    assert_eq!(e.svc.exclusions().unwrap().len(), 1);
    assert_eq!(e.svc.settings().theme, "dark");
}

#[test]
fn service_can_be_shared_across_threads() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<AppService>();
}

#[test]
fn health_check_is_read_only_and_reflects_the_last_scan() {
    let e = env();
    let before = e.svc.health_check().unwrap();
    assert!(before.score <= 100);
    assert!(before.checks.iter().any(|c| c.id == "uptime"));
    let rec = before
        .checks
        .iter()
        .find(|c| c.id == "reclaimable")
        .unwrap();
    assert_eq!(rec.status, health::HealthStatus::Info, "no scan yet");
    assert!(!e.svc.is_busy(), "a health check never takes the busy lock");
}

#[test]
fn custom_scan_validates_the_rule_selection() {
    let e = env();
    let none = e.svc.start_scan_rules(Some(&[]), &|_| {}).unwrap_err();
    assert_eq!(none.code, "empty_selection");
    let bad = e
        .svc
        .start_scan_rules(Some(&["no.such_rule".to_string()]), &|_| {})
        .unwrap_err();
    assert_eq!(bad.code, "unknown_rule");
    assert!(
        !e.svc.is_busy(),
        "a rejected selection never leaves the busy lock set"
    );

    let ok = e
        .svc
        .start_scan_rules(Some(&["win.user_temp".to_string()]), &|_| {})
        .unwrap();
    assert_eq!(ok.rules.len(), 1);
    assert_eq!(ok.rules[0].rule_id, "win.user_temp");
}

#[test]
fn rules_info_reports_live_facts_without_changing_anything() {
    let e = env();
    let info = e.svc.rules_info();
    assert_eq!(info.len(), 1);
    assert_eq!(info[0].id, "win.user_temp");
    assert!(info[0].supported && info[0].detected);
    assert!(!info[0].running, "the test process list is empty");
    assert!(!e.svc.is_busy());
}

// ---- duplicate finder ---------------------------------------------------------------

fn dup_env() -> (Env, String) {
    let e = env();
    let pics = e.root.join("Pics");
    fs::create_dir_all(pics.join("old")).unwrap();
    fs::write(pics.join("a.jpg"), vec![9u8; 4000]).unwrap();
    fs::write(pics.join("old/a-copy.jpg"), vec![9u8; 4000]).unwrap();
    fs::write(pics.join("old/a-copy2.jpg"), vec![9u8; 4000]).unwrap();
    fs::write(pics.join("b.jpg"), vec![8u8; 4000]).unwrap(); // same size, other content
    let id = e.svc.add_dup_folder(&pics).unwrap().id;
    (e, id)
}

fn dup_scan(e: &Env, id: &str) -> DupResultDto {
    e.svc
        .start_duplicate_scan(&[id.to_string()], 1000, &|_| {})
        .unwrap()
}

#[test]
fn duplicate_scan_groups_copies_and_changes_nothing() {
    let (e, id) = dup_env();
    let r = dup_scan(&e, &id);
    assert_eq!(r.group_count, 1);
    assert_eq!(r.file_count, 3);
    assert_eq!(r.wasted_bytes, 8000);
    assert!(binned(&e).is_empty());
    assert_eq!(e.svc.last_duplicates().unwrap().group_count, 1);
}

#[test]
fn duplicate_cleanup_recycles_the_chosen_copies_and_keeps_one() {
    let (e, id) = dup_env();
    let g = dup_scan(&e, &id).groups.remove(0);
    let doomed: Vec<String> = g.files.iter().skip(1).map(|f| f.id.clone()).collect();
    let plan = e.svc.preview_cleanup(&doomed, false).unwrap();
    assert_eq!(plan.total_items, 2);
    assert_eq!(plan.review_required_items, 2);
    let res = e
        .svc
        .execute_cleanup(&plan.plan_id, &plan.token, &|_| {})
        .unwrap();
    assert_eq!(res.recycled_items, 2);
    assert!(Path::new(&g.files[0].path).exists());
    assert!(!Path::new(&g.files[1].path).exists());
    assert!(!Path::new(&g.files[2].path).exists());
    // The group no longer has copies, so it disappears from the held result.
    assert_eq!(e.svc.last_duplicates().unwrap().group_count, 0);
}

#[test]
fn selecting_every_copy_is_refused() {
    let (e, id) = dup_env();
    let g = dup_scan(&e, &id).groups.remove(0);
    let all: Vec<String> = g.files.iter().map(|f| f.id.clone()).collect();
    let err = e.svc.preview_cleanup(&all, false).unwrap_err();
    assert_eq!(err.code, "keeps_no_copy");
    for f in &g.files {
        assert!(Path::new(&f.path).exists());
    }
}

#[test]
fn a_changed_keeper_stops_the_whole_cleanup() {
    let (e, id) = dup_env();
    let g = dup_scan(&e, &id).groups.remove(0);
    let doomed: Vec<String> = g.files.iter().skip(1).map(|f| f.id.clone()).collect();
    let plan = e.svc.preview_cleanup(&doomed, false).unwrap();
    std::thread::sleep(Duration::from_millis(30));
    fs::write(&g.files[0].path, vec![1u8; 4000]).unwrap(); // the kept copy changes
    let err = e
        .svc
        .execute_cleanup(&plan.plan_id, &plan.token, &|_| {})
        .unwrap_err();
    assert_eq!(err.code, "keeper_changed");
    assert!(binned(&e).is_empty());
    assert!(Path::new(&g.files[1].path).exists());
}

#[test]
fn a_deleted_keeper_stops_the_whole_cleanup() {
    let (e, id) = dup_env();
    let g = dup_scan(&e, &id).groups.remove(0);
    let doomed: Vec<String> = g.files.iter().skip(1).map(|f| f.id.clone()).collect();
    let plan = e.svc.preview_cleanup(&doomed, false).unwrap();
    fs::remove_file(&g.files[0].path).unwrap();
    let err = e
        .svc
        .execute_cleanup(&plan.plan_id, &plan.token, &|_| {})
        .unwrap_err();
    assert_eq!(err.code, "keeper_changed");
    assert!(binned(&e).is_empty());
}

#[test]
fn a_copy_changed_after_the_scan_is_skipped_not_recycled() {
    let (e, id) = dup_env();
    let g = dup_scan(&e, &id).groups.remove(0);
    let doomed: Vec<String> = g.files.iter().skip(1).map(|f| f.id.clone()).collect();
    let plan = e.svc.preview_cleanup(&doomed, false).unwrap();
    std::thread::sleep(Duration::from_millis(30));
    fs::write(&g.files[1].path, vec![5u8; 4000]).unwrap();
    let res = e
        .svc
        .execute_cleanup(&plan.plan_id, &plan.token, &|_| {})
        .unwrap();
    assert_eq!(res.recycled_items, 1);
    assert_eq!(res.skipped_items, 1);
    assert!(Path::new(&g.files[1].path).exists());
}

#[test]
fn dry_run_leaves_every_copy_in_place() {
    let (e, id) = dup_env();
    let g = dup_scan(&e, &id).groups.remove(0);
    let doomed: Vec<String> = g.files.iter().skip(1).map(|f| f.id.clone()).collect();
    let plan = e.svc.preview_cleanup(&doomed, true).unwrap();
    let res = e
        .svc
        .execute_cleanup(&plan.plan_id, &plan.token, &|_| {})
        .unwrap();
    assert_eq!(res.would_recycle_items, 2);
    assert!(binned(&e).is_empty());
    assert_eq!(e.svc.last_duplicates().unwrap().group_count, 1);
}

#[test]
fn folders_are_validated_and_referenced_by_id() {
    let (e, _) = dup_env();
    let git = e.root.join("proj/.git");
    fs::create_dir_all(&git).unwrap();
    assert_eq!(
        e.svc.add_dup_folder(&git).unwrap_err().code,
        "protected_folder"
    );
    assert_eq!(
        e.svc
            .add_dup_folder(&e.root.join("missing"))
            .unwrap_err()
            .code,
        "not_a_folder"
    );
    let file = e.root.join("plain.txt");
    fs::write(&file, b"x").unwrap();
    assert_eq!(
        e.svc.add_dup_folder(&file).unwrap_err().code,
        "not_a_folder"
    );
    assert_eq!(
        e.svc
            .start_duplicate_scan(&["C:\\Windows".to_string()], 1, &|_| {})
            .unwrap_err()
            .code,
        "unknown_folder"
    );
    assert_eq!(
        e.svc
            .start_duplicate_scan(&[], 1, &|_| {})
            .unwrap_err()
            .code,
        "empty_selection"
    );
}

#[test]
fn adding_the_same_folder_twice_returns_the_same_id() {
    let (e, id) = dup_env();
    let again = e.svc.add_dup_folder(&e.root.join("Pics")).unwrap();
    assert_eq!(again.id, id);
    assert_eq!(e.svc.dup_folders().iter().filter(|f| !f.known).count(), 1);
    e.svc.remove_dup_folder(&id);
    assert!(e.svc.dup_folders().iter().all(|f| f.id != id));
}

#[test]
fn quick_clean_selection_still_works_after_a_duplicate_scan() {
    let (e, id) = dup_env();
    dup_scan(&e, &id);
    let r = scan(&e);
    let plan = e.svc.preview_cleanup(&all_ids(&r), false).unwrap();
    let res = e
        .svc
        .execute_cleanup(&plan.plan_id, &plan.token, &|_| {})
        .unwrap();
    assert!(res.recycled_items > 0);
    assert_eq!(e.svc.last_duplicates().unwrap().group_count, 1);
}

// ---- startup manager ----------------------------------------------------------------

struct MemStartup(Mutex<Vec<hcleaner_platform::startup::StartupEntry>>);

impl hcleaner_platform::startup::StartupBackend for MemStartup {
    fn list(&self) -> std::result::Result<Vec<hcleaner_platform::startup::StartupEntry>, String> {
        Ok(self.0.lock().unwrap().clone())
    }
    fn set_enabled(
        &self,
        source: hcleaner_platform::startup::StartupSource,
        name: &str,
        enabled: bool,
    ) -> std::result::Result<(), String> {
        for e in self.0.lock().unwrap().iter_mut() {
            if e.source == source && e.name == name {
                e.enabled = enabled;
            }
        }
        Ok(())
    }
}

fn startup_env() -> Env {
    use hcleaner_platform::startup::{StartupEntry, StartupSource};
    let mut e = env();
    let entries = vec![
        StartupEntry {
            source: StartupSource::RunUser,
            name: "Zeta".into(),
            command: "C:\\z.exe".into(),
            enabled: true,
        },
        StartupEntry {
            source: StartupSource::RunMachine,
            name: "alpha".into(),
            command: "C:\\a.exe".into(),
            enabled: true,
        },
    ];
    let mut opts = options(&e.root, &e.temp, &e.bin, &e.data.join("s"));
    opts.startup = Some(Box::new(MemStartup(Mutex::new(entries))));
    e.svc = AppService::new(opts).unwrap();
    e
}

#[test]
fn startup_entries_are_listed_sorted_with_toggle_flags() {
    let e = startup_env();
    let v = e.svc.startup_entries().unwrap();
    assert_eq!(v[0].name, "alpha");
    assert!(!v[0].can_toggle);
    assert!(v[1].can_toggle);
    assert_eq!(v[1].id, "run_user:Zeta");
}

#[test]
fn per_user_entry_can_be_disabled_and_enabled_again() {
    let e = startup_env();
    let v = e.svc.set_startup_enabled("run_user:Zeta", false).unwrap();
    assert!(!v.iter().find(|x| x.name == "Zeta").unwrap().enabled);
    let v = e.svc.set_startup_enabled("run_user:Zeta", true).unwrap();
    assert!(v.iter().find(|x| x.name == "Zeta").unwrap().enabled);
}

#[test]
fn machine_entries_and_unknown_ids_are_refused() {
    let e = startup_env();
    assert_eq!(
        e.svc
            .set_startup_enabled("run_machine:alpha", false)
            .unwrap_err()
            .code,
        "startup_read_only"
    );
    assert_eq!(
        e.svc
            .set_startup_enabled("run_user:Nope", false)
            .unwrap_err()
            .code,
        "unknown_item"
    );
}

// ---- uninstaller --------------------------------------------------------------------

struct MemApps {
    apps: Vec<hcleaner_platform::uninstall::InstalledApp>,
    launched: Mutex<Vec<String>>,
}

struct SharedApps(std::sync::Arc<MemApps>);

impl hcleaner_platform::uninstall::InstalledAppsBackend for SharedApps {
    fn list(&self) -> std::result::Result<Vec<hcleaner_platform::uninstall::InstalledApp>, String> {
        Ok(self.0.apps.clone())
    }
    fn launch_uninstaller(
        &self,
        app: &hcleaner_platform::uninstall::InstalledApp,
    ) -> std::result::Result<(), String> {
        self.0.launched.lock().unwrap().push(app.key.clone());
        Ok(())
    }
}

fn apps_env() -> (Env, std::sync::Arc<MemApps>) {
    use hcleaner_platform::uninstall::{AppScope, InstalledApp};
    let mk = |key: &str, name: &str| InstalledApp {
        scope: AppScope::Machine,
        key: key.into(),
        name: name.into(),
        version: "1.0".into(),
        publisher: "Pub".into(),
        install_date: "20260101".into(),
        size_kb: 10,
        uninstall_command: "x.exe".into(),
        install_location: String::new(),
        icon: String::new(),
    };
    let mem = std::sync::Arc::new(MemApps {
        apps: vec![mk("k2", "zip tool"), mk("k1", "Alpha")],
        launched: Mutex::new(vec![]),
    });
    let mut e = env();
    let mut opts = options(&e.root, &e.temp, &e.bin, &e.data.join("a"));
    opts.apps = Some(Box::new(SharedApps(mem.clone())));
    e.svc = AppService::new(opts).unwrap();
    (e, mem)
}

#[test]
fn installed_apps_are_sorted_and_sized_in_bytes() {
    let (e, _) = apps_env();
    let v = e.svc.installed_apps().unwrap();
    assert_eq!(v[0].name, "Alpha");
    assert_eq!(v[0].size_bytes, 10 * 1024);
    assert_eq!(v[0].id, "machine:k1");
}

#[test]
fn only_a_listed_program_can_be_uninstalled() {
    let (e, mem) = apps_env();
    e.svc.start_uninstall("machine:k2").unwrap();
    assert_eq!(*mem.launched.lock().unwrap(), vec!["k2".to_string()]);
    assert_eq!(
        e.svc.start_uninstall("machine:nope").unwrap_err().code,
        "unknown_item"
    );
    assert_eq!(mem.launched.lock().unwrap().len(), 1);
}

#[test]
fn started_uninstalls_are_remembered_and_forgotten() {
    let (e, _) = apps_env();
    assert!(e.svc.recently_uninstalled().unwrap().is_empty());
    e.svc.start_uninstall("machine:k2").unwrap();
    let r = e.svc.recently_uninstalled().unwrap();
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].id, "machine:k2");
    // The fake backend still lists the program, so the uninstall did not finish.
    assert_eq!(r[0].status, "still_installed");
    assert!(r[0].expires_at > r[0].started_at);
    e.svc.forget_uninstalled("machine:k2").unwrap();
    assert!(e.svc.recently_uninstalled().unwrap().is_empty());
}

#[test]
fn old_uninstall_notes_expire() {
    let (e, _) = apps_env();
    let old = r#"[{"id":"machine:x","name":"Old","version":"","publisher":"","location":"","started_at":1000}]"#;
    let dir = e.data.join("a");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("uninstalled.json"), old).unwrap();
    assert!(e.svc.recently_uninstalled().unwrap().is_empty());
}

#[test]
fn programs_without_a_size_are_measured_from_their_folder() {
    use hcleaner_platform::uninstall::{AppScope, InstalledApp};
    let folder = tempfile::tempdir().unwrap();
    let prog = folder.path().join("a").join("Prog");
    std::fs::create_dir_all(&prog).unwrap();
    std::fs::write(prog.join("x.bin"), vec![0u8; 300]).unwrap();
    let mem = std::sync::Arc::new(MemApps {
        apps: vec![InstalledApp {
            scope: AppScope::User,
            key: "p".into(),
            name: "Prog".into(),
            version: String::new(),
            publisher: String::new(),
            install_date: String::new(),
            size_kb: 0,
            uninstall_command: "x.exe".into(),
            install_location: prog.to_string_lossy().into_owned(),
            icon: String::new(),
        }],
        launched: Mutex::new(vec![]),
    });
    let mut e = env();
    let mut opts = options(&e.root, &e.temp, &e.bin, &e.data.join("m"));
    opts.apps = Some(Box::new(SharedApps(mem)));
    e.svc = AppService::new(opts).unwrap();
    let list = e.svc.installed_apps().unwrap();
    assert!(list[0].size_measurable);
    assert!(list[0].run_count.is_none());
    let sizes = e.svc.measure_app_sizes().unwrap();
    assert_eq!(sizes[0].size_bytes, 300);
    assert!(sizes[0].complete);
}

struct FakeIcons;
impl hcleaner_platform::icons::IconBackend for FakeIcons {
    fn icon_png(&self, path: &str, _: i32) -> Option<Vec<u8>> {
        path.ends_with("a.exe").then(|| vec![1, 2, 3])
    }
}

#[test]
fn icons_come_only_from_a_listed_programs_own_icon_path() {
    use hcleaner_platform::uninstall::{AppScope, InstalledApp};
    let mk = |key: &str, icon: &str| InstalledApp {
        scope: AppScope::Machine,
        key: key.into(),
        name: key.into(),
        version: String::new(),
        publisher: String::new(),
        install_date: String::new(),
        size_kb: 1,
        uninstall_command: "x.exe".into(),
        install_location: String::new(),
        icon: icon.into(),
    };
    let mem = std::sync::Arc::new(MemApps {
        apps: vec![
            mk("a", r#""C:\P\a.exe",0"#),
            mk("b", r"C:\P\b.exe"),
            mk("c", ""),
        ],
        launched: Mutex::new(vec![]),
    });
    let mut e = env();
    let mut opts = options(&e.root, &e.temp, &e.bin, &e.data.join("i"));
    opts.apps = Some(Box::new(SharedApps(mem)));
    opts.icons = Some(Box::new(FakeIcons));
    e.svc = AppService::new(opts).unwrap();
    let ids: Vec<String> = ["machine:a", "machine:b", "machine:c", "machine:zzz"]
        .map(String::from)
        .to_vec();
    let icons = e.svc.app_icons(&ids).unwrap();
    assert_eq!(icons.len(), 1);
    assert_eq!(icons[0].id, "machine:a");
    assert_eq!(icons[0].png_base64, "AQID");
}

// ---- drivers --------------------------------------------------------------------------

struct MemDrivers {
    updates: Option<Vec<hcleaner_platform::drivers::DriverUpdate>>,
    catalog: Vec<hcleaner_platform::drivers::CatalogHit>,
    catalog_seen: std::sync::Arc<Mutex<Vec<String>>>,
}

impl hcleaner_platform::drivers::DriversBackend for MemDrivers {
    fn installed(
        &self,
    ) -> std::result::Result<Vec<hcleaner_platform::drivers::InstalledDriver>, String> {
        use hcleaner_platform::drivers::InstalledDriver;
        let d = |name: &str, class: &str, id: &str| InstalledDriver {
            name: name.into(),
            version: "1.0".into(),
            date: "20250101".into(),
            manufacturer: "M".into(),
            class: class.into(),
            device_id: id.into(),
        };
        Ok(vec![
            d(
                "Realtek Audio",
                "MEDIA",
                r"HDAUDIO\FUNC_01&VEN_10EC&DEV_0295\4&1",
            ),
            d("Wi-Fi Card", "NET", r"PCI\VEN_14C3&DEV_7961\4&2"),
            d("Virtual thing", "SYSTEM", r"ROOT\VIRT\0000"),
        ])
    }
    fn available(
        &self,
    ) -> std::result::Result<Vec<hcleaner_platform::drivers::DriverUpdate>, String> {
        self.updates.clone().ok_or_else(|| "offline".to_string())
    }
    fn catalog(
        &self,
        ids: &[String],
    ) -> std::result::Result<Vec<hcleaner_platform::drivers::CatalogHit>, String> {
        self.catalog_seen
            .lock()
            .unwrap()
            .extend(ids.iter().cloned());
        Ok(self.catalog.clone())
    }
}

fn drivers_env(updates: Option<Vec<hcleaner_platform::drivers::DriverUpdate>>) -> Env {
    let mut e = env();
    let mut opts = options(&e.root, &e.temp, &e.bin, &e.data.join("d"));
    opts.drivers = Some(Box::new(MemDrivers {
        updates,
        catalog: vec![],
        catalog_seen: Default::default(),
    }));
    e.svc = AppService::new(opts).unwrap();
    e
}

fn wifi_update() -> hcleaner_platform::drivers::DriverUpdate {
    hcleaner_platform::drivers::DriverUpdate {
        title: "MediaTek - Net - 26.40.2.589".into(),
        class: "NET".into(),
        manufacturer: "MediaTek".into(),
        model: "Wi-Fi 6".into(),
        version: "26.40.2.589".into(),
        date: "20260928".into(),
        hardware_id: r"PCI\VEN_14C3&DEV_7961".into(),
    }
}

#[test]
fn drivers_with_an_offered_update_are_outdated_and_the_rest_current() {
    let e = drivers_env(Some(vec![wifi_update()]));
    let s = e.svc.scan_drivers().unwrap();
    assert!(s.update_check_ok);
    assert_eq!(s.outdated.len(), 1);
    assert_eq!(s.outdated[0].name, "Wi-Fi Card");
    assert_eq!(s.outdated[0].new_version, "26.40.2.589");
    assert_eq!(s.outdated[0].category, "network");
    assert_eq!(s.current.len(), 1);
    assert_eq!(s.current[0].name, "Realtek Audio");
}

#[test]
fn an_unreachable_update_service_does_not_hide_installed_drivers() {
    let s = drivers_env(None).svc.scan_drivers().unwrap();
    assert!(!s.update_check_ok);
    assert!(s.outdated.is_empty());
    assert_eq!(s.current.len(), 2);
}

#[test]
fn ignored_drivers_move_to_their_own_list_and_can_come_back() {
    let e = drivers_env(Some(vec![wifi_update()]));
    let id = e.svc.scan_drivers().unwrap().outdated[0].id.clone();
    e.svc.ignore_driver(&id).unwrap();
    let s = e.svc.scan_drivers().unwrap();
    assert!(s.outdated.is_empty());
    assert_eq!(s.ignored.len(), 1);
    e.svc.unignore_driver(&id).unwrap();
    assert_eq!(e.svc.scan_drivers().unwrap().outdated.len(), 1);
    assert_eq!(
        e.svc.ignore_driver("../etc").unwrap_err().code,
        "unknown_item"
    );
}

#[test]
fn a_newer_catalog_driver_makes_a_device_outdated_and_virtual_devices_are_hidden() {
    use hcleaner_platform::drivers::CatalogHit;
    let hit = |id: &str, version: &str| CatalogHit {
        hardware_id: id.into(),
        title: "t".into(),
        version: version.into(),
        date: "20260101".into(),
    };
    let seen: std::sync::Arc<Mutex<Vec<String>>> = Default::default();
    let mut e = env();
    let mut opts = options(&e.root, &e.temp, &e.bin, &e.data.join("c"));
    opts.drivers = Some(Box::new(MemDrivers {
        updates: Some(vec![]),
        catalog: vec![
            hit(r"HDAUDIO\FUNC_01&VEN_10EC&DEV_0295", "2.0"),
            hit(r"PCI\VEN_14C3&DEV_7961", "0.9"),
        ],
        catalog_seen: seen.clone(),
    }));
    e.svc = AppService::new(opts).unwrap();
    let s = e.svc.scan_drivers().unwrap();
    assert_eq!(s.outdated.len(), 1);
    assert_eq!(s.outdated[0].name, "Realtek Audio");
    assert_eq!(s.outdated[0].new_version, "2.0");
    // The older catalog entry does not count; the virtual device is not listed at all.
    assert_eq!(s.current.len(), 1);
    assert!(seen.lock().unwrap().iter().all(|i| !i.starts_with("ROOT")));
}

// ---- advisory tools -----------------------------------------------------------------

struct MemTools {
    opened: Mutex<Vec<String>>,
    started: Mutex<Vec<String>>,
}

struct SharedTools(std::sync::Arc<MemTools>);

impl hcleaner_platform::tools::ToolsBackend for SharedTools {
    fn open(&self, t: hcleaner_platform::tools::Target) -> std::result::Result<(), String> {
        self.0.opened.lock().unwrap().push(t.code().into());
        Ok(())
    }
    fn upgrades(&self) -> std::result::Result<Vec<hcleaner_platform::tools::AppUpdate>, String> {
        let mk = |id: &str, name: &str| hcleaner_platform::tools::AppUpdate {
            id: id.into(),
            name: name.into(),
            version: "1".into(),
            available: "2".into(),
        };
        Ok(vec![mk("Z.Zed", "zed"), mk("A.Alpha", "Alpha")])
    }
    fn start_upgrade(&self, id: &str) -> std::result::Result<(), String> {
        self.0.started.lock().unwrap().push(id.into());
        Ok(())
    }
}

fn tools_env() -> (Env, std::sync::Arc<MemTools>) {
    let mem = std::sync::Arc::new(MemTools {
        opened: Mutex::new(vec![]),
        started: Mutex::new(vec![]),
    });
    let mut e = env();
    let mut opts = options(&e.root, &e.temp, &e.bin, &e.data.join("t"));
    opts.tools = Some(Box::new(SharedTools(mem.clone())));
    e.svc = AppService::new(opts).unwrap();
    (e, mem)
}

#[test]
fn only_known_windows_pages_can_be_opened() {
    let (e, mem) = tools_env();
    e.svc.open_windows_page("power").unwrap();
    assert_eq!(
        e.svc.open_windows_page("cmd.exe").unwrap_err().code,
        "unknown_item"
    );
    assert_eq!(*mem.opened.lock().unwrap(), vec!["power".to_string()]);
}

#[test]
fn only_listed_updates_can_be_started() {
    let (e, mem) = tools_env();
    let v = e.svc.software_updates().unwrap();
    assert_eq!(v[0].name, "Alpha");
    e.svc.start_software_update("Z.Zed").unwrap();
    assert_eq!(
        e.svc.start_software_update("Evil.Pkg").unwrap_err().code,
        "unknown_item"
    );
    assert_eq!(*mem.started.lock().unwrap(), vec!["Z.Zed".to_string()]);
}

#[test]
fn speedup_report_is_read_only_and_bounded() {
    let (e, _) = tools_env();
    let r = e.svc.speedup_report().unwrap();
    assert!(r.processes.len() <= 8);
    assert!(r.memory_total_bytes > 0);
}
