use serde::{Deserialize, Serialize};

/// Why an item was refused. Codes are stable: the UI maps them to translated messages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "code", content = "detail", rename_all = "snake_case")]
pub enum RejectReason {
    NotFound,
    /// Canonical path differs from the one recorded at scan time (symlink/junction swap).
    PathChanged,
    /// The scan root itself was replaced or no longer matches.
    ParentReplaced,
    OutsideApprovedRoots,
    IsApprovedRoot,
    Protected,
    Excluded,
    ReparsePoint,
    CloudPlaceholder,
    /// A single file was replaced or modified after the scan.
    IdentityChanged,
    /// A directory gained, lost or changed files after the scan.
    StructureChanged,
    RiskProtected,
    RecycleBinUnavailable,
    Io(String),
}

impl RejectReason {
    pub fn code(&self) -> &'static str {
        match self {
            RejectReason::NotFound => "not_found",
            RejectReason::PathChanged => "path_changed",
            RejectReason::ParentReplaced => "parent_replaced",
            RejectReason::OutsideApprovedRoots => "outside_approved_roots",
            RejectReason::IsApprovedRoot => "is_approved_root",
            RejectReason::Protected => "protected",
            RejectReason::Excluded => "excluded",
            RejectReason::ReparsePoint => "reparse_point",
            RejectReason::CloudPlaceholder => "cloud_placeholder",
            RejectReason::IdentityChanged => "identity_changed",
            RejectReason::StructureChanged => "structure_changed",
            RejectReason::RiskProtected => "risk_protected",
            RejectReason::RecycleBinUnavailable => "recycle_bin_unavailable",
            RejectReason::Io(_) => "io_error",
        }
    }
}
