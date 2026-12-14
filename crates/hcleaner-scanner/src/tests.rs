use super::*;
use hcleaner_core::{Category, RiskLevel};
use hcleaner_rules::{Rule, Strategy};
use hcleaner_safety::PathCmp;
use std::fs::{self, OpenOptions};
use std::time::{Duration, SystemTime};

struct Fx {
    _tmp: tempfile::TempDir,
    base: PathBuf,
    resolver: PathResolver,
    policy: SafetyPolicy,
    excl: ExclusionSet,
}

fn fx() -> Fx {
    let tmp = tempfile::tempdir().unwrap();
    let base = canonical(tmp.path()).unwrap().join("tmp");
    fs::create_dir_all(&base).unwrap();
    Fx {
        resolver: PathResolver::new().with("TEMP", &base),
        policy: SafetyPolicy::new(PathCmp::native(), vec![]),
        excl: ExclusionSet::native(),
        base,
        _tmp: tmp,
    }
}

fn rule(min_age_days: u32) -> Rule {
    Rule {
        id: "test.temp".into(),
        name: "Test".into(),
        category: Category::UserTemp,
        application: "Test".into(),
        description: "d".into(),
        os: vec![ScanConfig::current_os().into()],
        detect_any: vec![],
        roots: vec!["%TEMP%".into()],
        include_names: vec![],
        exclude_names: vec![],
        blocked_by_processes: vec![],
        min_age_days,
        risk: RiskLevel::Safe,
        default_selected: true,
        regenerates: false,
        consequence: "temporary_files".into(),
        strategy: Strategy::ChildEntries,
    }
}

/// Sets the modification time of `path` (a file or a directory) `days` in the past.
fn set_old(path: &Path, days: u64) {
    let t = SystemTime::now() - Duration::from_secs(days * 86_400);
    let mut o = OpenOptions::new();
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        o.access_mode(0x0100)
            .share_mode(7)
            .custom_flags(0x0200_0000); // FILE_WRITE_ATTRIBUTES, backup semantics
    }
    #[cfg(not(windows))]
    {
        o.read(true);
    }
    o.open(path).unwrap().set_modified(t).unwrap();
}

fn age_tree(path: &Path, days: u64) {
    if path.is_dir() {
        for e in fs::read_dir(path).unwrap() {
            age_tree(&e.unwrap().path(), days);
        }
    }
    set_old(path, days);
}

fn write_old(path: &Path, bytes: usize, days: u64) {
    fs::write(path, vec![b'x'; bytes]).unwrap();
    set_old(path, days);
}

fn scan_with(f: &Fx, rules: &[Rule], cfg: ScanConfig) -> ScanReport {
    let s = Scanner {
        rules,
        resolver: &f.resolver,
        policy: &f.policy,
        exclusions: &f.excl,
        config: cfg,
    };
    s.scan(&CancelToken::new(), &|_| {})
}

#[test]
fn offers_old_entries_only_and_measures_them() {
    let f = fx();
    write_old(&f.base.join("old.tmp"), 1000, 30);
    write_old(&f.base.join("young.tmp"), 500, 0);
    fs::create_dir_all(f.base.join("olddir/sub")).unwrap();
    write_old(&f.base.join("olddir/a.bin"), 200, 40);
    write_old(&f.base.join("olddir/sub/b.bin"), 300, 40);
    age_tree(&f.base.join("olddir"), 40);

    let r = scan_with(&f, &[rule(7)], ScanConfig::default());
    let names: Vec<_> = r
        .items
        .iter()
        .map(|i| i.path.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        names,
        vec!["old.tmp", "olddir"],
        "sorted by size, young file excluded"
    );
    assert_eq!(r.items[1].logical_bytes, 500);
    assert_eq!(r.items[1].file_count, 2);
    assert_eq!(r.rules[0].skipped.too_new, 1);
    assert!(r.items.iter().all(|i| i.selected_by_default));
    // ids are backend generated, unique and prefixed with the session id
    assert!(r.items[0].id.starts_with(&r.session_id));
    assert_ne!(r.items[0].id, r.items[1].id);
}

#[test]
fn directory_with_one_young_file_is_not_offered() {
    let f = fx();
    fs::create_dir_all(f.base.join("d")).unwrap();
    write_old(&f.base.join("d/old"), 100, 60);
    write_old(&f.base.join("d/new"), 100, 0);
    age_tree(&f.base.join("d/old"), 60);
    let r = scan_with(&f, &[rule(7)], ScanConfig::default());
    assert!(r.items.is_empty());
    assert_eq!(r.rules[0].skipped.too_new, 1);
}

#[test]
fn global_minimum_age_and_size_override_rule_values() {
    let f = fx();
    write_old(&f.base.join("a"), 1000, 10);
    write_old(&f.base.join("b"), 10, 30);
    let r = scan_with(
        &f,
        &[rule(1)],
        ScanConfig {
            min_age_days_override: 20,
            ..Default::default()
        },
    );
    assert_eq!(r.items.len(), 1);
    assert_eq!(r.items[0].path.file_name().unwrap(), "b");
    let r = scan_with(
        &f,
        &[rule(1)],
        ScanConfig {
            min_size_bytes: 100,
            ..Default::default()
        },
    );
    assert_eq!(r.items.len(), 1);
    assert_eq!(r.items[0].path.file_name().unwrap(), "a");
    assert_eq!(r.rules[0].skipped.too_small, 1);
}

#[test]
fn include_and_exclude_name_patterns() {
    let f = fx();
    write_old(&f.base.join("thumbcache_32.db"), 10, 5);
    write_old(&f.base.join("thumbcache_96.db"), 10, 5);
    write_old(&f.base.join("desktop.ini"), 10, 5);
    let mut r = rule(1);
    r.include_names = vec!["thumbcache_*.db".into()];
    r.exclude_names = vec!["*_96.db".into()];
    let rep = scan_with(&f, &[r], ScanConfig::default());
    assert_eq!(rep.items.len(), 1);
    assert_eq!(rep.items[0].path.file_name().unwrap(), "thumbcache_32.db");
}

#[test]
fn user_exclusions_hide_files_and_protect_folders_containing_them() {
    let mut f = fx();
    write_old(&f.base.join("keep.tmp"), 10, 30);
    write_old(&f.base.join("junk.tmp"), 10, 30);
    fs::create_dir_all(f.base.join("proj")).unwrap();
    write_old(&f.base.join("proj/inside.tmp"), 10, 30);
    write_old(&f.base.join("proj/other.tmp"), 10, 30);
    age_tree(&f.base.join("proj"), 30);
    f.excl.add(f.base.join("keep.tmp"));
    f.excl.add(f.base.join("proj/inside.tmp"));
    let r = scan_with(&f, &[rule(7)], ScanConfig::default());
    let names: Vec<_> = r
        .items
        .iter()
        .map(|i| i.path.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["junk.tmp"]);
    assert_eq!(r.rules[0].skipped.excluded, 2);
}

#[test]
fn protected_content_is_never_offered() {
    let f = fx();
    fs::create_dir_all(f.base.join("repo/.git")).unwrap();
    write_old(&f.base.join("repo/.git/config"), 10, 90);
    age_tree(&f.base.join("repo"), 90);
    write_old(&f.base.join(".env"), 10, 90);
    write_old(&f.base.join("cert.pem"), 10, 90);
    write_old(&f.base.join("fine.tmp"), 10, 90);
    let r = scan_with(&f, &[rule(7)], ScanConfig::default());
    let names: Vec<_> = r
        .items
        .iter()
        .map(|i| i.path.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["fine.tmp"]);
    assert_eq!(r.rules[0].skipped.protected, 3);
}

#[test]
fn missing_root_and_unsupported_os_and_undetected_rules_are_reported() {
    let f = fx();
    let mut missing = rule(1);
    missing.id = "missing".into();
    missing.roots = vec!["%TEMP%\\does_not_exist".into()];
    let mut other_os = rule(1);
    other_os.id = "other_os".into();
    other_os.os = vec!["plan9".into()];
    let mut undetected = rule(1);
    undetected.id = "undetected".into();
    undetected.detect_any = vec!["%TEMP%\\marker_missing".into()];
    let r = scan_with(&f, &[missing, other_os, undetected], ScanConfig::default());
    let status = |id: &str| r.rules.iter().find(|s| s.rule_id == id).unwrap().status;
    assert_eq!(status("missing"), RuleStatus::RootMissing);
    assert_eq!(status("other_os"), RuleStatus::UnsupportedOs);
    assert_eq!(status("undetected"), RuleStatus::NotDetected);
    assert!(r.items.is_empty());
}

#[test]
fn empty_root_and_empty_directories_yield_nothing() {
    let f = fx();
    fs::create_dir_all(f.base.join("emptydir")).unwrap();
    set_old(&f.base.join("emptydir"), 30);
    let r = scan_with(&f, &[rule(7)], ScanConfig::default());
    assert!(r.items.is_empty());
    assert!(!r.cancelled);
}

#[test]
fn vietnamese_and_unicode_names_are_handled() {
    let f = fx();
    let dir = f.base.join("Bộ nhớ đệm ứng dụng");
    fs::create_dir_all(&dir).unwrap();
    write_old(&dir.join("Tệp tạm — số 1.tmp"), 64, 30);
    age_tree(&dir, 30);
    write_old(&f.base.join("日本語.tmp"), 8, 30);
    let r = scan_with(&f, &[rule(7)], ScanConfig::default());
    assert_eq!(r.items.len(), 2);
    assert!(
        r.items
            .iter()
            .any(|i| i.path.to_string_lossy().contains("Bộ nhớ đệm"))
    );
}

#[test]
fn very_long_paths_are_measured() {
    let f = fx();
    let mut deep = f.base.join("long");
    for i in 0..14 {
        deep = deep.join(format!(
            "segment_number_{i:02}_with_a_long_descriptive_name"
        ));
    }
    assert!(deep.to_string_lossy().len() > 400);
    fs::create_dir_all(&deep).unwrap();
    write_old(&deep.join("deep.bin"), 123, 30);
    age_tree(&f.base.join("long"), 30);
    let r = scan_with(&f, &[rule(7)], ScanConfig::default());
    assert_eq!(r.items.len(), 1);
    assert_eq!(r.items[0].logical_bytes, 123);
}

#[test]
fn scanning_is_read_only() {
    let f = fx();
    write_old(&f.base.join("a.tmp"), 100, 30);
    fs::create_dir_all(f.base.join("d")).unwrap();
    write_old(&f.base.join("d/b.tmp"), 100, 30);
    age_tree(&f.base.join("d"), 30);
    let snapshot = |p: &Path| {
        let mut v: Vec<(PathBuf, u64, SystemTime)> = Vec::new();
        fn walk(p: &Path, v: &mut Vec<(PathBuf, u64, SystemTime)>) {
            for e in fs::read_dir(p).unwrap() {
                let e = e.unwrap();
                let m = e.metadata().unwrap();
                v.push((e.path(), m.len(), m.modified().unwrap()));
                if m.is_dir() {
                    walk(&e.path(), v);
                }
            }
        }
        walk(p, &mut v);
        v.sort();
        v
    };
    let before = snapshot(&f.base);
    let _ = scan_with(&f, &[rule(7)], ScanConfig::default());
    assert_eq!(before, snapshot(&f.base));
}

#[test]
fn cancelled_scan_returns_partial_report_flagged_as_cancelled() {
    let f = fx();
    for i in 0..300 {
        write_old(&f.base.join(format!("f{i:03}.tmp")), 10, 30);
    }
    let cancel = CancelToken::new();
    let c2 = cancel.clone();
    let s = Scanner {
        rules: &[rule(7)],
        resolver: &f.resolver,
        policy: &f.policy,
        exclusions: &f.excl,
        config: ScanConfig {
            workers: 1,
            ..Default::default()
        },
    };
    let rep = s.scan(&cancel, &move |p| {
        if p.entries_examined >= 1 {
            c2.cancel();
        }
    });
    assert!(rep.cancelled);
    assert!(rep.items.len() < 300, "got {} items", rep.items.len());

    let pre = CancelToken::new();
    pre.cancel();
    let rep = s.scan(&pre, &|_| {});
    assert!(rep.cancelled && rep.items.is_empty());
}

#[test]
fn progress_is_reported_and_final_snapshot_is_complete() {
    let f = fx();
    for i in 0..20 {
        write_old(&f.base.join(format!("f{i}.tmp")), 10, 30);
    }
    let last = std::sync::Mutex::new(ScanProgress::default());
    let s = Scanner {
        rules: &[rule(7)],
        resolver: &f.resolver,
        policy: &f.policy,
        exclusions: &f.excl,
        config: ScanConfig::default(),
    };
    let rep = s.scan(&CancelToken::new(), &|p| *last.lock().unwrap() = p);
    let last = last.lock().unwrap().clone();
    assert_eq!(last.items_found, 20);
    assert_eq!(last.bytes_found, 200);
    assert_eq!(last.rules_done, 1);
    assert_eq!(rep.items.len(), 20);
}

#[cfg(unix)]
#[test]
fn symlinks_are_skipped_and_never_followed() {
    let f = fx();
    let outside = tempfile::tempdir().unwrap();
    write_old(&outside.path().join("big.bin"), 5000, 30);
    std::os::unix::fs::symlink(outside.path(), f.base.join("linkdir")).unwrap();
    std::os::unix::fs::symlink(outside.path().join("big.bin"), f.base.join("linkfile")).unwrap();
    write_old(&f.base.join("real.tmp"), 10, 30);
    let r = scan_with(&f, &[rule(7)], ScanConfig::default());
    assert_eq!(r.items.len(), 1);
    assert_eq!(r.rules[0].skipped.reparse_point, 2);
}

#[cfg(unix)]
#[test]
fn symlinked_scan_root_is_rejected() {
    let f = fx();
    let real = tempfile::tempdir().unwrap();
    write_old(&real.path().join("x.tmp"), 10, 30);
    let link_root = f.base.join("linked_root");
    std::os::unix::fs::symlink(real.path(), &link_root).unwrap();
    let r = f.resolver.clone().with("LINKED", &link_root);
    let mut rl = rule(1);
    rl.roots = vec!["%LINKED%".into()];
    let s = Scanner {
        rules: &[rl],
        resolver: &r,
        policy: &f.policy,
        exclusions: &f.excl,
        config: ScanConfig::default(),
    };
    let rep = s.scan(&CancelToken::new(), &|_| {});
    assert!(rep.items.is_empty());
    assert_eq!(rep.rules[0].status, RuleStatus::RootRejected);
}

#[cfg(unix)]
#[test]
fn unreadable_subfolders_are_counted_not_fatal() {
    use std::os::unix::fs::PermissionsExt;
    let f = fx();
    let d = f.base.join("locked");
    fs::create_dir_all(d.join("secret")).unwrap();
    write_old(&d.join("ok.bin"), 10, 30);
    write_old(&d.join("secret/hidden.bin"), 10, 30);
    age_tree(&d, 30);
    fs::set_permissions(d.join("secret"), fs::Permissions::from_mode(0o000)).unwrap();
    let readable_anyway = fs::read_dir(d.join("secret")).is_ok(); // running as root
    let r = scan_with(&f, &[rule(7)], ScanConfig::default());
    fs::set_permissions(d.join("secret"), fs::Permissions::from_mode(0o755)).unwrap();
    if !readable_anyway {
        assert_eq!(r.rules[0].skipped.unreadable_entries, 1);
    }
    assert!(r.items.len() <= 1);
}

#[test]
fn protected_scan_root_is_rejected() {
    let mut f = fx();
    f.policy = SafetyPolicy::new(PathCmp::native(), vec![f.base.clone()]);
    write_old(&f.base.join("a.tmp"), 10, 30);
    let r = scan_with(&f, &[rule(1)], ScanConfig::default());
    assert!(r.items.is_empty());
    assert_eq!(r.rules[0].status, RuleStatus::RootRejected);
    assert_eq!(r.warnings[0].code, "root_is_protected");
}

/// Manual benchmark on synthetic data (`cargo test -p hcleaner-scanner --release -- --ignored --nocapture`).
/// Not part of the normal run: it creates tens of thousands of files in a temp directory.
#[test]
#[ignore]
fn bench_scan_synthetic_tree() {
    let f = fx();
    let dirs = 200usize;
    let files_per_dir = 100usize;
    for d in 0..dirs {
        let dir = f.base.join(format!("cache{d:03}"));
        fs::create_dir_all(dir.join("sub")).unwrap();
        for n in 0..files_per_dir {
            fs::write(dir.join(format!("f{n}.bin")), [b'x'; 512]).unwrap();
        }
        age_tree(&dir, 30);
    }
    for workers in [1usize, 4] {
        let started = std::time::Instant::now();
        let r = scan_with(
            &f,
            &[rule(7)],
            ScanConfig {
                workers,
                ..ScanConfig::default()
            },
        );
        let ms = started.elapsed().as_millis();
        println!(
            "BENCH workers={workers} items={} entries={} elapsed_ms={ms}",
            r.items.len(),
            r.entries_examined
        );
        assert_eq!(r.items.len(), dirs);
    }
}

#[test]
fn rule_is_skipped_while_its_program_is_running() {
    let f = fx();
    write_old(&f.base.join("cache.bin"), 1000, 30);
    let mut r = rule(7);
    r.blocked_by_processes = vec!["browser.exe".into()];
    let running = ScanConfig {
        running_processes: vec!["explorer.exe".into(), "Browser.EXE".into()],
        ..Default::default()
    };
    let rep = scan_with(&f, &[r.clone()], running);
    assert!(rep.items.is_empty());
    assert_eq!(rep.rules[0].status, RuleStatus::AppRunning);

    let closed = ScanConfig {
        running_processes: vec!["explorer.exe".into()],
        ..Default::default()
    };
    let rep = scan_with(&f, &[r], closed);
    assert_eq!(rep.items.len(), 1);
    assert_eq!(rep.rules[0].status, RuleStatus::Scanned);
}

#[test]
fn wildcard_profile_roots_are_scanned_with_the_same_safety_checks() {
    let f = fx();
    let tmp_root = f.base.clone();
    for profile in ["Default", "Profile 1"] {
        let cache = tmp_root.join("User Data").join(profile).join("Cache");
        fs::create_dir_all(&cache).unwrap();
        write_old(&cache.join("data_0"), 500, 3);
    }
    let mut r = rule(0);
    r.blocked_by_processes = vec!["browser.exe".into()];
    r.roots = vec!["%TEMP%\\User Data\\*\\Cache".into()];
    let rep = scan_with(&f, &[r], ScanConfig::default());
    assert_eq!(rep.items.len(), 2, "one item per profile");
    assert_eq!(rep.rules[0].status, RuleStatus::Scanned);
}
