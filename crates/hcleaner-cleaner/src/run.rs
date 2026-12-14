use crate::plan::ConfirmedPlan;
use crate::recycler::Recycler;
use hcleaner_core::{CancelToken, ScanItem, now_unix};
use hcleaner_safety::{ExclusionSet, RejectReason, SafetyPolicy, validate_item};
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemOutcome {
    /// Moved to the Recycle Bin.
    Recycled,
    /// Dry run: it would have been moved.
    WouldRecycle,
    /// Refused by the safety checks; nothing was touched.
    Skipped(RejectReason),
    /// The Recycle Bin refused or an I/O error occurred; the item was left in place.
    Failed(String),
    /// Cleanup was cancelled before this item.
    Cancelled,
}

#[derive(Debug, Clone)]
pub struct ItemResult {
    pub item_id: String,
    pub rule_id: String,
    pub path: PathBuf,
    pub logical_bytes: u64,
    pub file_count: u64,
    pub outcome: ItemOutcome,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResultTotals {
    pub recycled_items: u64,
    pub recycled_bytes: u64,
    pub recycled_files: u64,
    pub would_recycle_items: u64,
    pub would_recycle_bytes: u64,
    pub skipped_items: u64,
    pub failed_items: u64,
    pub cancelled_items: u64,
}

/// Measured free space of the drive holding a scan root, before and after the cleanup.
/// Moving data to the Recycle Bin usually frees nothing until the bin is emptied.
#[derive(Debug, Clone)]
pub struct FreeSpaceChange {
    pub root: PathBuf,
    pub before: Option<u64>,
    pub after: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct CleanupResult {
    pub plan_id: String,
    pub dry_run: bool,
    pub started_unix: i64,
    pub duration_ms: u64,
    pub cancelled: bool,
    pub items: Vec<ItemResult>,
    pub totals: ResultTotals,
    pub free_space: Vec<FreeSpaceChange>,
}

#[derive(Debug, Clone)]
pub struct CleanupProgress {
    pub done: u64,
    pub total: u64,
    pub recycled_bytes: u64,
}

pub struct ExecContext<'a> {
    pub policy: &'a SafetyPolicy,
    pub exclusions: &'a ExclusionSet,
    pub recycler: &'a dyn Recycler,
    pub cancel: &'a CancelToken,
    /// Returns free bytes of the drive that holds a path (for measured before/after values).
    pub free_space: &'a (dyn Fn(&Path) -> Option<u64> + Sync),
}

/// Executes a confirmed plan. Items are processed one at a time; each is validated again
/// immediately before it is recycled.
pub fn execute(
    plan: &ConfirmedPlan<'_>,
    ctx: &ExecContext<'_>,
    on_progress: &dyn Fn(CleanupProgress),
) -> CleanupResult {
    let plan = plan.plan();
    let started = Instant::now();
    let started_unix = now_unix();
    let dry_run = plan.dry_run();

    let mut roots: Vec<PathBuf> = Vec::new();
    for i in plan.items() {
        if !roots.iter().any(|r| ctx.policy.cmp().same(r, &i.root)) {
            roots.push(i.root.clone());
        }
    }
    let before: Vec<Option<u64>> = if dry_run {
        roots.iter().map(|_| None).collect()
    } else {
        roots.iter().map(|r| (ctx.free_space)(r)).collect()
    };

    let total = plan.items().len() as u64;
    let mut results = Vec::with_capacity(plan.items().len());
    let mut totals = ResultTotals::default();
    let mut cancelled = false;

    for (n, item) in plan.items().iter().enumerate() {
        let outcome = if ctx.cancel.is_cancelled() {
            cancelled = true;
            ItemOutcome::Cancelled
        } else {
            process_item(item, ctx, dry_run)
        };
        match &outcome {
            ItemOutcome::Recycled => {
                totals.recycled_items += 1;
                totals.recycled_bytes += item.logical_bytes;
                totals.recycled_files += item.file_count;
            }
            ItemOutcome::WouldRecycle => {
                totals.would_recycle_items += 1;
                totals.would_recycle_bytes += item.logical_bytes;
            }
            ItemOutcome::Skipped(_) => totals.skipped_items += 1,
            ItemOutcome::Failed(_) => totals.failed_items += 1,
            ItemOutcome::Cancelled => totals.cancelled_items += 1,
        }
        results.push(ItemResult {
            item_id: item.id.clone(),
            rule_id: item.rule_id.clone(),
            path: item.path.clone(),
            logical_bytes: item.logical_bytes,
            file_count: item.file_count,
            outcome,
        });
        on_progress(CleanupProgress {
            done: n as u64 + 1,
            total,
            recycled_bytes: totals.recycled_bytes,
        });
    }

    let free_space = roots
        .into_iter()
        .zip(before)
        .map(|(root, before)| {
            let after = if dry_run {
                None
            } else {
                (ctx.free_space)(&root)
            };
            FreeSpaceChange {
                root,
                before,
                after,
            }
        })
        .collect();

    CleanupResult {
        plan_id: plan.plan_id().to_string(),
        dry_run,
        started_unix,
        duration_ms: started.elapsed().as_millis() as u64,
        cancelled,
        items: results,
        totals,
        free_space,
    }
}

fn process_item(item: &ScanItem, ctx: &ExecContext<'_>, dry_run: bool) -> ItemOutcome {
    if let Err(reason) = validate_item(item, ctx.policy, ctx.exclusions, ctx.cancel) {
        return ItemOutcome::Skipped(reason);
    }
    if dry_run {
        return ItemOutcome::WouldRecycle;
    }
    if !ctx.recycler.available_for(&item.real_path) {
        return ItemOutcome::Skipped(RejectReason::RecycleBinUnavailable);
    }
    // No fallback of any kind: an error here leaves the item exactly where it is.
    match ctx.recycler.recycle(&item.real_path) {
        Ok(()) => {
            if item.real_path.exists() {
                ItemOutcome::Failed("the item is still present after recycling".into())
            } else {
                ItemOutcome::Recycled
            }
        }
        Err(e) => ItemOutcome::Failed(e),
    }
}
