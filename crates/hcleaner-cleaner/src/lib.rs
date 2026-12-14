//! Cleanup: build an immutable plan from a scan, confirm it, then recycle item by item.
//!
//! * Items are referenced by backend ids; the caller never supplies a path.
//! * Every item is re-validated immediately before it is touched.
//! * Removal means "move to the Recycle Bin". There is no permanent-delete code path and
//!   no fallback to one: if the Recycle Bin cannot take an item, the item stays where it is.

mod plan;
mod recycler;
mod run;

pub use plan::{CleanupPlan, ConfirmedPlan, PlanError, PlanTotals};
pub use recycler::{Recycler, SystemRecycler};
pub use run::{
    CleanupProgress, CleanupResult, ExecContext, FreeSpaceChange, ItemOutcome, ItemResult,
    ResultTotals, execute,
};

#[cfg(test)]
mod tests;
