use hcleaner_core::{RiskLevel, ScanItem, new_id, now_unix};
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanError {
    EmptySelection,
    UnknownItem(String),
    ProtectedItem(String),
    TokenMismatch,
}

impl std::fmt::Display for PlanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PlanError::EmptySelection => write!(f, "nothing is selected"),
            PlanError::UnknownItem(id) => write!(f, "unknown scan item `{id}`"),
            PlanError::ProtectedItem(id) => {
                write!(f, "item `{id}` is protected and cannot be cleaned")
            }
            PlanError::TokenMismatch => write!(f, "confirmation does not match the previewed plan"),
        }
    }
}
impl std::error::Error for PlanError {}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlanTotals {
    pub items: u64,
    pub files: u64,
    pub logical_bytes: u64,
    pub size_on_disk: u64,
    pub regenerable_bytes: u64,
    pub review_required_items: u64,
}

/// An immutable description of what a cleanup will do. Fields are private: once built it
/// cannot be edited, only confirmed or discarded.
#[derive(Debug, Clone)]
pub struct CleanupPlan {
    plan_id: String,
    created_unix: i64,
    dry_run: bool,
    items: Vec<ScanItem>,
    hash: String,
    totals: PlanTotals,
}

/// Proof that the user confirmed exactly this plan.
#[derive(Debug)]
pub struct ConfirmedPlan<'a> {
    plan: &'a CleanupPlan,
}

impl<'a> ConfirmedPlan<'a> {
    pub fn plan(&self) -> &'a CleanupPlan {
        self.plan
    }
}

impl CleanupPlan {
    /// Builds a plan from the scan items held by the backend and the ids the user selected.
    pub fn build(
        scan_items: &[ScanItem],
        selected_ids: &[String],
        dry_run: bool,
    ) -> Result<Self, PlanError> {
        if selected_ids.is_empty() {
            return Err(PlanError::EmptySelection);
        }
        let mut seen = HashSet::new();
        let mut items: Vec<ScanItem> = Vec::new();
        for id in selected_ids {
            if !seen.insert(id.as_str()) {
                continue; // duplicates are ignored
            }
            let item = scan_items
                .iter()
                .find(|i| &i.id == id)
                .ok_or_else(|| PlanError::UnknownItem(id.clone()))?;
            if item.risk == RiskLevel::Protected {
                return Err(PlanError::ProtectedItem(id.clone()));
            }
            items.push(item.clone());
        }
        // An item nested inside another selected item would be removed twice: keep the outer one.
        let paths: Vec<_> = items.iter().map(|i| i.real_path.clone()).collect();
        items.retain(|i| {
            !paths
                .iter()
                .any(|p| i.real_path != *p && i.real_path.starts_with(p))
        });

        let mut totals = PlanTotals::default();
        for i in &items {
            totals.items += 1;
            totals.files += i.file_count;
            totals.logical_bytes += i.logical_bytes;
            totals.size_on_disk += i.size_on_disk;
            if i.regenerates {
                totals.regenerable_bytes += i.logical_bytes;
            }
            if i.risk == RiskLevel::ReviewRequired {
                totals.review_required_items += 1;
            }
        }
        let hash = plan_hash(&items, dry_run);
        Ok(Self {
            plan_id: new_id("p"),
            created_unix: now_unix(),
            dry_run,
            items,
            hash,
            totals,
        })
    }

    pub fn plan_id(&self) -> &str {
        &self.plan_id
    }
    pub fn created_unix(&self) -> i64 {
        self.created_unix
    }
    pub fn dry_run(&self) -> bool {
        self.dry_run
    }
    pub fn items(&self) -> &[ScanItem] {
        &self.items
    }
    /// Token the UI must echo back to confirm exactly this plan.
    pub fn hash(&self) -> &str {
        &self.hash
    }
    pub fn totals(&self) -> &PlanTotals {
        &self.totals
    }

    pub fn confirm(&self, token: &str) -> Result<ConfirmedPlan<'_>, PlanError> {
        if token == self.hash && plan_hash(&self.items, self.dry_run) == self.hash {
            Ok(ConfirmedPlan { plan: self })
        } else {
            Err(PlanError::TokenMismatch)
        }
    }
}

fn plan_hash(items: &[ScanItem], dry_run: bool) -> String {
    let mut h = blake3::Hasher::new();
    h.update(b"hcleaner-plan-v1");
    h.update(&[u8::from(dry_run)]);
    for i in items {
        h.update(i.id.as_bytes());
        h.update(i.real_path.to_string_lossy().as_bytes());
        h.update(i.root.to_string_lossy().as_bytes());
        h.update(&i.fingerprint.logical_bytes.to_le_bytes());
        h.update(&i.fingerprint.file_count.to_le_bytes());
        h.update(&i.fingerprint.newest_modified_ns.to_le_bytes());
    }
    h.finalize().to_hex().to_string()
}
