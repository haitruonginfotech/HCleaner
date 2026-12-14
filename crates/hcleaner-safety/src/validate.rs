//! Re-validation of one scan item right before it is touched.

use crate::measure::{Blocker, Guard, fingerprint_of};
use crate::pathutil::canonical;
use crate::policy::{ExclusionSet, SafetyPolicy};
use crate::reject::RejectReason;
use hcleaner_core::{CancelToken, EntryKind, RiskLevel, ScanItem};
use hcleaner_platform::fsmeta;
use std::fs;
use std::io::ErrorKind;

fn map_blocker(b: Blocker) -> RejectReason {
    match b {
        Blocker::ReparsePoint => RejectReason::ReparsePoint,
        Blocker::CloudPlaceholder => RejectReason::CloudPlaceholder,
        Blocker::Excluded => RejectReason::Excluded,
        Blocker::ProtectedName => RejectReason::Protected,
        Blocker::Cancelled => RejectReason::Io("cancelled".into()),
    }
}

/// Every check that must pass for an item to be recycled. Nothing here changes the disk.
pub fn validate_item(
    item: &ScanItem,
    policy: &SafetyPolicy,
    exclusions: &ExclusionSet,
    cancel: &CancelToken,
) -> Result<(), RejectReason> {
    let cmp = policy.cmp();

    if item.risk == RiskLevel::Protected {
        return Err(RejectReason::RiskProtected);
    }

    // 1. The entry must still exist and must not have become a link / placeholder.
    let meta = match fs::symlink_metadata(&item.path) {
        Ok(m) => m,
        Err(e) if e.kind() == ErrorKind::NotFound => return Err(RejectReason::NotFound),
        Err(e) => return Err(RejectReason::Io(e.to_string())),
    };
    if fsmeta::is_link_or_reparse(&meta) {
        return Err(RejectReason::ReparsePoint);
    }
    if fsmeta::is_cloud_placeholder(&meta) {
        return Err(RejectReason::CloudPlaceholder);
    }

    // 2. Path resolution must give exactly what the scan saw (swapped parents/junctions).
    let real = canonical(&item.path).map_err(|e| RejectReason::Io(e.to_string()))?;
    if !cmp.same(&real, &item.real_path) {
        return Err(RejectReason::PathChanged);
    }
    let root = canonical(&item.root).map_err(|_| RejectReason::ParentReplaced)?;
    if !cmp.same(&root, &item.root) {
        return Err(RejectReason::ParentReplaced);
    }

    // 3. Approved-root containment.
    if cmp.same(&real, &root) {
        return Err(RejectReason::IsApprovedRoot);
    }
    if !cmp.strictly_within(&real, &root) {
        return Err(RejectReason::OutsideApprovedRoots);
    }
    // Items are direct children of their root; anything deeper means the parent changed.
    match real.parent() {
        Some(parent) if cmp.same(parent, &root) => {}
        _ => return Err(RejectReason::ParentReplaced),
    }

    // 4. Protected policy and *current* exclusions (they may have been added after the scan).
    policy.check(&real)?;
    if exclusions.covers(&real) {
        return Err(RejectReason::Excluded);
    }

    // 5. Identity: the entry (and for directories the whole subtree) is unchanged.
    let guard = Guard { policy, exclusions };
    let (now, _) = fingerprint_of(&item.path, &meta, &guard, cancel).map_err(map_blocker)?;
    if now != item.fingerprint {
        return Err(match item.kind {
            EntryKind::File => RejectReason::IdentityChanged,
            EntryKind::Directory => RejectReason::StructureChanged,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pathutil::PathCmp;
    use hcleaner_core::Category;
    use std::path::{Path, PathBuf};
    use std::thread::sleep;
    use std::time::Duration;

    struct Fx {
        _tmp: tempfile::TempDir,
        root: PathBuf,
        policy: SafetyPolicy,
        excl: ExclusionSet,
    }

    fn fx() -> Fx {
        let tmp = tempfile::tempdir().unwrap();
        let root = canonical(tmp.path()).unwrap().join("scanroot");
        fs::create_dir_all(&root).unwrap();
        Fx {
            _tmp: tmp,
            root,
            policy: SafetyPolicy::new(PathCmp::new(false), vec![]),
            excl: ExclusionSet::new(PathCmp::new(false)),
        }
    }

    fn make_item(f: &Fx, path: &Path) -> ScanItem {
        let meta = fs::symlink_metadata(path).unwrap();
        let g = Guard {
            policy: &f.policy,
            exclusions: &f.excl,
        };
        let (fp, m) = fingerprint_of(path, &meta, &g, &CancelToken::new()).unwrap();
        ScanItem {
            id: "i1".into(),
            rule_id: "t".into(),
            category: Category::UserTemp,
            application: "Test".into(),
            path: path.to_path_buf(),
            real_path: canonical(path).unwrap(),
            root: f.root.clone(),
            kind: fp.kind,
            logical_bytes: m.logical,
            size_on_disk: m.on_disk,
            file_count: m.files,
            modified_unix: 0,
            risk: RiskLevel::Safe,
            selected_by_default: true,
            regenerates: true,
            fingerprint: fp,
        }
    }

    fn check(f: &Fx, item: &ScanItem) -> Result<(), RejectReason> {
        validate_item(item, &f.policy, &f.excl, &CancelToken::new())
    }

    #[test]
    fn unchanged_file_and_dir_pass() {
        let f = fx();
        fs::write(f.root.join("a.tmp"), b"abc").unwrap();
        fs::create_dir_all(f.root.join("d/sub")).unwrap();
        fs::write(f.root.join("d/sub/x"), b"1").unwrap();
        assert_eq!(check(&f, &make_item(&f, &f.root.join("a.tmp"))), Ok(()));
        assert_eq!(check(&f, &make_item(&f, &f.root.join("d"))), Ok(()));
    }

    #[test]
    fn modified_file_is_rejected() {
        let f = fx();
        let p = f.root.join("a.tmp");
        fs::write(&p, b"abc").unwrap();
        let item = make_item(&f, &p);
        sleep(Duration::from_millis(20));
        fs::write(&p, b"abcdef").unwrap();
        assert_eq!(check(&f, &item), Err(RejectReason::IdentityChanged));
    }

    #[test]
    fn directory_with_new_file_is_rejected() {
        let f = fx();
        let d = f.root.join("d");
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("one"), b"1").unwrap();
        let item = make_item(&f, &d);
        sleep(Duration::from_millis(20));
        fs::write(d.join("two"), b"2").unwrap();
        assert_eq!(check(&f, &item), Err(RejectReason::StructureChanged));
    }

    #[test]
    fn replaced_directory_is_rejected() {
        let f = fx();
        let d = f.root.join("d");
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("one"), b"1").unwrap();
        let item = make_item(&f, &d);
        sleep(Duration::from_millis(20));
        fs::remove_dir_all(&d).unwrap();
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("one"), b"1").unwrap(); // same shape, different identity
        assert_eq!(check(&f, &item), Err(RejectReason::StructureChanged));
    }

    #[test]
    fn missing_entry_is_reported() {
        let f = fx();
        let p = f.root.join("gone.tmp");
        fs::write(&p, b"x").unwrap();
        let item = make_item(&f, &p);
        fs::remove_file(&p).unwrap();
        assert_eq!(check(&f, &item), Err(RejectReason::NotFound));
    }

    #[test]
    fn protected_risk_never_passes() {
        let f = fx();
        let p = f.root.join("a.tmp");
        fs::write(&p, b"x").unwrap();
        let mut item = make_item(&f, &p);
        item.risk = RiskLevel::Protected;
        assert_eq!(check(&f, &item), Err(RejectReason::RiskProtected));
    }

    #[test]
    fn exclusion_added_after_scan_is_honored() {
        let mut f = fx();
        let p = f.root.join("a.tmp");
        fs::write(&p, b"x").unwrap();
        let item = make_item(&f, &p);
        f.excl.add(p.clone());
        assert_eq!(check(&f, &item), Err(RejectReason::Excluded));
    }

    #[test]
    fn tampered_paths_are_rejected() {
        let f = fx();
        let outside = tempfile::tempdir().unwrap();
        let victim = canonical(outside.path()).unwrap().join("victim.txt");
        fs::write(&victim, b"precious").unwrap();
        let p = f.root.join("a.tmp");
        fs::write(&p, b"x").unwrap();

        // Item whose path points outside of its approved root.
        let mut item = make_item(&f, &p);
        item.path = victim.clone();
        item.real_path = victim.clone();
        assert_eq!(check(&f, &item), Err(RejectReason::OutsideApprovedRoots));

        // Item equal to the root itself.
        let mut item = make_item(&f, &p);
        item.path = f.root.clone();
        item.real_path = f.root.clone();
        assert_eq!(check(&f, &item), Err(RejectReason::IsApprovedRoot));
        assert!(victim.exists());
    }

    #[cfg(unix)]
    #[test]
    fn entry_replaced_by_symlink_is_rejected() {
        let f = fx();
        let outside = tempfile::tempdir().unwrap();
        let target = canonical(outside.path()).unwrap();
        fs::write(target.join("secret"), b"s").unwrap();
        let d = f.root.join("d");
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("x"), b"1").unwrap();
        let item = make_item(&f, &d);
        fs::remove_dir_all(&d).unwrap();
        std::os::unix::fs::symlink(&target, &d).unwrap();
        assert_eq!(check(&f, &item), Err(RejectReason::ReparsePoint));
        assert!(target.join("secret").exists());
    }

    #[cfg(unix)]
    #[test]
    fn swapped_scan_root_is_rejected() {
        let f = fx();
        let p = f.root.join("a.tmp");
        fs::write(&p, b"x").unwrap();
        let item = make_item(&f, &p);
        // Replace the whole root with a symlink to another directory holding a same-named file.
        let other = tempfile::tempdir().unwrap();
        let other_root = canonical(other.path()).unwrap();
        fs::write(other_root.join("a.tmp"), b"x").unwrap();
        fs::remove_dir_all(&f.root).unwrap();
        std::os::unix::fs::symlink(&other_root, &f.root).unwrap();
        let r = check(&f, &item);
        assert!(
            matches!(
                r,
                Err(RejectReason::ReparsePoint)
                    | Err(RejectReason::ParentReplaced)
                    | Err(RejectReason::PathChanged)
            ),
            "got {r:?}"
        );
        assert!(other_root.join("a.tmp").exists());
    }
}
