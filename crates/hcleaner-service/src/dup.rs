//! Duplicate finder on top of the same safety pipeline as every other cleanup: items are
//! backend-owned [`ScanItem`]s, plans are immutable, execution re-validates each file and
//! only ever uses the Recycle Bin.
//!
//! Extra rules for duplicates: the user picks the folders (through a backend-owned folder
//! dialog; the UI only refers to them by id), nothing is selected by default, and a plan can
//! never remove every copy of a file. Right before execution each kept copy is re-measured
//! to prove it is still there and unchanged.

use crate::dto::{self, *};
use crate::{AppService, Result, ServiceError, lock};
use hcleaner_cleaner::CleanupPlan;
use hcleaner_core::{CancelToken, ScanItem};
use hcleaner_safety::{Guard, canonical, fingerprint_of};
use hcleaner_scanner::duplicates::{DupConfig, DupPhase, DupProgress, DupReport, find_duplicates};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Standard folders offered by default, if they exist and are allowed.
const KNOWN_FOLDERS: &[&str] = &[
    "Downloads",
    "Documents",
    "Pictures",
    "Videos",
    "Music",
    "Desktop",
];

#[derive(Default)]
pub(crate) struct DupState {
    pub folders: Vec<(String, PathBuf)>,
    pub next_id: u32,
}

impl AppService {
    fn known_dup_folders(&self) -> Vec<(String, String, PathBuf)> {
        let Some(profile) = self.resolver.var("USERPROFILE") else {
            return vec![];
        };
        KNOWN_FOLDERS
            .iter()
            .filter_map(|name| {
                let p = profile.join(name);
                let real = canonical(&p).ok()?;
                (real.is_dir() && self.dup_policy.check(&real).is_ok())
                    .then(|| (format!("known:{name}"), (*name).to_string(), real))
            })
            .collect()
    }

    /// A scan folder must be allowed by the policy, and its own name must not be a protected
    /// one (`.git`, `.ssh`, ...): the policy treats the last path component as a file.
    fn check_dup_folder(&self, real: &Path) -> Result<()> {
        let protected_name = real.file_name().is_some_and(|n| {
            self.dup_policy
                .name_is_protected(&n.to_string_lossy(), true)
        });
        if protected_name || self.dup_policy.check(real).is_err() {
            return Err(ServiceError::new("protected_folder", dto::display(real)));
        }
        Ok(())
    }

    /// Folders the duplicate finder can scan: standard user folders plus the ones the user added.
    pub fn dup_folders(&self) -> Vec<DupFolderDto> {
        let mut out: Vec<DupFolderDto> = self
            .known_dup_folders()
            .into_iter()
            .map(|(id, name, p)| DupFolderDto {
                id,
                name,
                path: dto::display(&p),
                known: true,
            })
            .collect();
        for (id, p) in &lock(&self.dup).folders {
            out.push(DupFolderDto {
                id: id.clone(),
                name: p
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| dto::display(p)),
                path: dto::display(p),
                known: false,
            });
        }
        out
    }

    /// Registers a folder the user picked. The path must come from the backend's own folder
    /// dialog; it is validated here and from then on only its id is used.
    pub fn add_dup_folder(&self, path: &Path) -> Result<DupFolderDto> {
        let meta = std::fs::symlink_metadata(path)
            .map_err(|e| ServiceError::new("not_a_folder", e.to_string()))?;
        if hcleaner_platform::fsmeta::is_link_or_reparse(&meta) || !meta.is_dir() {
            return Err(ServiceError::new("not_a_folder", dto::display(path)));
        }
        let real = canonical(path).map_err(|e| ServiceError::new("not_a_folder", e.to_string()))?;
        self.check_dup_folder(&real)?;
        if lock(&self.exclusions).covers(&real) {
            return Err(ServiceError::new("protected_folder", dto::display(&real)));
        }
        if let Some(k) = self
            .known_dup_folders()
            .into_iter()
            .find(|(_, _, p)| self.dup_policy.cmp().same(p, &real))
        {
            return Ok(DupFolderDto {
                id: k.0,
                name: k.1,
                path: dto::display(&k.2),
                known: true,
            });
        }
        let mut st = lock(&self.dup);
        if let Some((id, p)) = st
            .folders
            .iter()
            .find(|(_, p)| self.dup_policy.cmp().same(p, &real))
        {
            return Ok(DupFolderDto {
                id: id.clone(),
                name: p
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                path: dto::display(p),
                known: false,
            });
        }
        st.next_id += 1;
        let id = format!("user:{}", st.next_id);
        st.folders.push((id.clone(), real.clone()));
        Ok(DupFolderDto {
            id,
            name: real
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            path: dto::display(&real),
            known: false,
        })
    }

    pub fn remove_dup_folder(&self, id: &str) {
        lock(&self.dup).folders.retain(|(i, _)| i != id);
    }

    /// Scans the chosen folders for files with identical content. Read-only.
    pub fn start_duplicate_scan(
        &self,
        folder_ids: &[String],
        min_size_bytes: u64,
        on_progress: &(dyn Fn(DupProgressDto) + Sync),
    ) -> Result<DupResultDto> {
        if folder_ids.is_empty() {
            return Err(ServiceError::new("empty_selection", "no folders selected"));
        }
        let all = self.dup_folders();
        let mut folders: Vec<PathBuf> = Vec::new();
        for id in folder_ids {
            let f = all
                .iter()
                .find(|f| &f.id == id)
                .ok_or_else(|| ServiceError::new("unknown_folder", id))?;
            // Re-resolve right now: the folder may have been replaced since it was added.
            let real = canonical(Path::new(&f.path))
                .map_err(|e| ServiceError::new("not_a_folder", e.to_string()))?;
            self.check_dup_folder(&real)?;
            folders.push(real);
        }
        let _guard = self.begin()?;
        let cancel = CancelToken::new();
        lock(&self.state).cancel = Some(cancel.clone());
        let cores = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(2);
        let config = DupConfig {
            min_size_bytes,
            workers: self.settings().workers(cores),
        };
        let exclusions = lock(&self.exclusions).clone();
        let report = find_duplicates(
            &folders,
            &self.dup_policy,
            &exclusions,
            &config,
            &cancel,
            &|p: DupProgress| {
                on_progress(DupProgressDto {
                    phase: match p.phase {
                        DupPhase::Listing => "listing",
                        DupPhase::Hashing => "hashing",
                    }
                    .into(),
                    files_examined: p.files_examined,
                    hashed: p.hashed,
                    to_hash: p.to_hash,
                })
            },
        );
        let dto = dup_dto(&report);
        let mut st = lock(&self.state);
        st.last_dups = Some(Arc::new(report));
        st.cancel = None;
        Ok(dto)
    }

    pub fn last_duplicates(&self) -> Option<DupResultDto> {
        let r = lock(&self.state).last_dups.clone()?;
        Some(dup_dto(&r))
    }

    /// A plan may never remove every copy: in each group at least one file must stay.
    pub(crate) fn check_keeps_a_copy(report: &DupReport, selected: &[String]) -> Result<()> {
        let chosen: HashSet<&str> = selected.iter().map(String::as_str).collect();
        for g in &report.groups {
            let removed = g
                .item_ids
                .iter()
                .filter(|id| chosen.contains(id.as_str()))
                .count();
            if removed >= g.item_ids.len() {
                return Err(ServiceError::new(
                    "keeps_no_copy",
                    "every copy of a file is selected",
                ));
            }
        }
        Ok(())
    }

    /// Right before execution: every group touched by the plan must still have a kept copy
    /// that exists and is unchanged since it was hashed. Nothing is touched when this fails.
    pub(crate) fn check_keepers(&self, report: &DupReport, plan: &CleanupPlan) -> Result<()> {
        let planned: HashSet<&str> = plan.items().iter().map(|i| i.id.as_str()).collect();
        let exclusions = lock(&self.exclusions).clone();
        let guard = Guard {
            policy: &self.dup_policy,
            exclusions: &exclusions,
        };
        let cancel = CancelToken::new();
        for g in &report.groups {
            if !g.item_ids.iter().any(|id| planned.contains(id.as_str())) {
                continue;
            }
            let ok = g
                .item_ids
                .iter()
                .filter(|id| !planned.contains(id.as_str()))
                .filter_map(|id| report.items.iter().find(|i| &i.id == id))
                .any(|keeper: &ScanItem| {
                    std::fs::symlink_metadata(&keeper.path)
                        .ok()
                        .and_then(|m| fingerprint_of(&keeper.path, &m, &guard, &cancel).ok())
                        .is_some_and(|(fp, _)| fp == keeper.fingerprint)
                });
            if !ok {
                return Err(ServiceError::new(
                    "keeper_changed",
                    "the copy that should be kept is missing or changed",
                ));
            }
        }
        Ok(())
    }
}

pub(crate) fn dup_dto(r: &DupReport) -> DupResultDto {
    let groups: Vec<DupGroupDto> = r
        .groups
        .iter()
        .map(|g| DupGroupDto {
            id: g.id.clone(),
            size: g.size,
            wasted_bytes: g.wasted_bytes(),
            files: g
                .item_ids
                .iter()
                .filter_map(|id| r.items.iter().find(|i| &i.id == id))
                .map(|i| DupFileDto {
                    id: i.id.clone(),
                    path: dto::display(&i.path),
                    modified_unix: i.modified_unix,
                })
                .collect(),
        })
        .collect();
    DupResultDto {
        session_id: r.session_id.clone(),
        started_unix: r.started_unix,
        duration_ms: r.duration_ms,
        cancelled: r.cancelled,
        files_examined: r.files_examined,
        group_count: groups.len() as u64,
        file_count: r.items.len() as u64,
        wasted_bytes: r.wasted_bytes,
        groups,
        skipped: DupSkippedDto {
            too_small: r.skipped.too_small,
            excluded: r.skipped.excluded,
            protected: r.skipped.protected,
            reparse_point: r.skipped.reparse_point,
            cloud_placeholder: r.skipped.cloud_placeholder,
            unreadable: r.skipped.unreadable,
        },
    }
}

/// Drops recycled files from a held report; groups left with fewer than two copies vanish.
pub(crate) fn prune(report: &DupReport, recycled: &[&str]) -> DupReport {
    let mut next = report.clone();
    next.items.retain(|i| !recycled.contains(&i.id.as_str()));
    let alive: HashSet<&str> = next.items.iter().map(|i| i.id.as_str()).collect();
    for g in &mut next.groups {
        g.item_ids.retain(|id| alive.contains(id.as_str()));
    }
    next.groups.retain(|g| g.item_ids.len() > 1);
    let in_groups: HashSet<String> = next
        .groups
        .iter()
        .flat_map(|g| g.item_ids.iter().cloned())
        .collect();
    next.items.retain(|i| in_groups.contains(&i.id));
    next.wasted_bytes = next.groups.iter().map(|g| g.wasted_bytes()).sum();
    next
}
