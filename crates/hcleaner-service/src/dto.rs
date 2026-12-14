//! Data sent to the UI / printed by the CLI. Paths are display strings only; the UI refers
//! to items by backend ids and can never hand a path back for removal.

use hcleaner_core::{Category, RiskLevel, ScanItem};
use hcleaner_database::CleanupRecord;
use hcleaner_platform::system::{DiskInfo, SystemOverview};
use serde::Serialize;

pub fn display(p: &std::path::Path) -> String {
    p.to_string_lossy().into_owned()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanItemDto {
    pub id: String,
    pub rule_id: String,
    pub category: Category,
    pub application: String,
    pub path: String,
    pub is_dir: bool,
    pub logical_bytes: u64,
    pub size_on_disk: u64,
    pub file_count: u64,
    pub modified_unix: i64,
    pub risk: RiskLevel,
    pub selected_by_default: bool,
    pub regenerates: bool,
    pub consequence: String,
}

impl ScanItemDto {
    pub fn from_item(i: &ScanItem, consequence: &str) -> Self {
        Self {
            id: i.id.clone(),
            rule_id: i.rule_id.clone(),
            category: i.category,
            application: i.application.clone(),
            path: display(&i.path),
            is_dir: i.kind == hcleaner_core::EntryKind::Directory,
            logical_bytes: i.logical_bytes,
            size_on_disk: i.size_on_disk,
            file_count: i.file_count,
            modified_unix: i.modified_unix,
            risk: i.risk,
            selected_by_default: i.selected_by_default,
            regenerates: i.regenerates,
            consequence: consequence.to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkippedDto {
    pub too_new: u64,
    pub excluded: u64,
    pub reparse_point: u64,
    pub cloud_placeholder: u64,
    pub protected: u64,
    pub too_small: u64,
    pub unreadable_entries: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleSummaryDto {
    pub rule_id: String,
    pub name: String,
    pub status: String,
    pub items: u64,
    pub logical_bytes: u64,
    pub size_on_disk: u64,
    pub skipped: SkippedDto,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WarningDto {
    pub rule_id: String,
    pub code: String,
    pub path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanTotalsDto {
    pub items: u64,
    pub logical_bytes: u64,
    pub size_on_disk: u64,
    /// Logical bytes of SAFE items: the estimated reclaimable storage.
    pub estimated_reclaimable_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanResultDto {
    pub session_id: String,
    pub started_unix: i64,
    pub duration_ms: u64,
    pub cancelled: bool,
    pub entries_examined: u64,
    pub items: Vec<ScanItemDto>,
    pub rules: Vec<RuleSummaryDto>,
    pub warnings: Vec<WarningDto>,
    pub totals: ScanTotalsDto,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanProgressDto {
    pub entries_examined: u64,
    pub items_found: u64,
    pub bytes_found: u64,
    pub rules_done: u64,
    pub rules_total: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanItemDto {
    pub id: String,
    pub rule_id: String,
    pub path: String,
    pub is_dir: bool,
    pub logical_bytes: u64,
    pub size_on_disk: u64,
    pub file_count: u64,
    pub risk: RiskLevel,
    pub regenerates: bool,
    pub consequence: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanDto {
    pub plan_id: String,
    /// Echoed back by the UI to confirm exactly this plan.
    pub token: String,
    pub dry_run: bool,
    pub created_unix: i64,
    pub items: Vec<PlanItemDto>,
    pub total_items: u64,
    pub total_files: u64,
    pub logical_bytes: u64,
    pub size_on_disk: u64,
    pub regenerable_bytes: u64,
    pub review_required_items: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupProgressDto {
    pub done: u64,
    pub total: u64,
    pub recycled_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemResultDto {
    pub item_id: String,
    pub rule_id: String,
    pub path: String,
    pub logical_bytes: u64,
    pub file_count: u64,
    /// `recycled`, `would_recycle`, `skipped`, `failed`, `cancelled`.
    pub outcome: String,
    /// Stable reason code for `skipped` items.
    pub reason: Option<String>,
    /// OS message for `failed` items.
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FreeSpaceDto {
    pub root: String,
    pub before: Option<u64>,
    pub after: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupResultDto {
    pub plan_id: String,
    pub dry_run: bool,
    pub started_unix: i64,
    pub duration_ms: u64,
    pub cancelled: bool,
    pub recycled_items: u64,
    pub recycled_bytes: u64,
    pub recycled_files: u64,
    pub would_recycle_items: u64,
    pub would_recycle_bytes: u64,
    pub skipped_items: u64,
    pub failed_items: u64,
    pub cancelled_items: u64,
    pub items: Vec<ItemResultDto>,
    pub free_space: Vec<FreeSpaceDto>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReclaimableDto {
    pub logical_bytes: u64,
    pub based_on_scan_unix: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleInfoDto {
    pub id: String,
    pub name: String,
    pub application: String,
    pub description: String,
    pub category: hcleaner_core::Category,
    pub risk: hcleaner_core::RiskLevel,
    pub default_selected: bool,
    pub regenerates: bool,
    pub consequence: String,
    /// The rule applies to this operating system.
    pub supported: bool,
    /// The program or folder the rule targets exists on this machine.
    pub detected: bool,
    pub blocked_by: Vec<String>,
    /// A program in `blocked_by` is running now: close it before scanning.
    pub running: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DashboardDto {
    pub system: SystemOverview,
    pub disks: Vec<DiskInfo>,
    pub last_scan_unix: Option<i64>,
    pub last_cleanup: Option<CleanupRecord>,
    pub estimated_reclaimable: Option<ReclaimableDto>,
    pub recent_cleanups: Vec<CleanupRecord>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfoDto {
    pub name: &'static str,
    pub publisher: &'static str,
    pub version: &'static str,
    pub repository: &'static str,
    pub data_dir: String,
    pub database_recovered: bool,
}

// ---- duplicate finder ---------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DupFolderDto {
    /// Backend id; scans refer to folders by id, never by path.
    pub id: String,
    pub name: String,
    pub path: String,
    /// A standard user folder (Downloads, Pictures, ...) rather than one the user added.
    pub known: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DupFileDto {
    pub id: String,
    pub path: String,
    pub modified_unix: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DupGroupDto {
    pub id: String,
    /// Size of one copy.
    pub size: u64,
    pub wasted_bytes: u64,
    pub files: Vec<DupFileDto>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DupSkippedDto {
    pub too_small: u64,
    pub excluded: u64,
    pub protected: u64,
    pub reparse_point: u64,
    pub cloud_placeholder: u64,
    pub unreadable: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DupResultDto {
    pub session_id: String,
    pub started_unix: i64,
    pub duration_ms: u64,
    pub cancelled: bool,
    pub files_examined: u64,
    pub group_count: u64,
    pub file_count: u64,
    pub wasted_bytes: u64,
    pub groups: Vec<DupGroupDto>,
    pub skipped: DupSkippedDto,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DupProgressDto {
    /// `listing` or `hashing`.
    pub phase: String,
    pub files_examined: u64,
    pub hashed: u64,
    pub to_hash: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartupEntryDto {
    /// Backend id (`source:name`); the UI changes entries only by this id.
    pub id: String,
    pub source: String,
    pub name: String,
    pub command: String,
    pub enabled: bool,
    pub can_toggle: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledAppDto {
    /// Backend id (`scope:key`); the UI can only start the uninstaller of a listed program.
    pub id: String,
    pub name: String,
    pub version: String,
    pub publisher: String,
    pub install_date: String,
    pub size_bytes: u64,
    pub scope: String,
    /// True when `install_date` is the folder's creation date, not a date the program reported.
    pub install_date_estimated: bool,
    /// Program folder as a display string (empty when unknown).
    pub location: String,
    /// True when the size could be measured later from the program folder (see `measure_app_sizes`).
    pub size_measurable: bool,
    /// Starts seen by Windows (UserAssist); `None` when Windows has no record, never a guess.
    pub run_count: Option<u32>,
    /// `YYYYMMDD` of the last recorded start.
    pub last_used: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DriverItemDto {
    /// Stable backend id; the UI can only ignore or restore ids it was given.
    pub id: String,
    pub name: String,
    pub category: String,
    pub manufacturer: String,
    pub installed_version: String,
    /// `YYYYMMDD` of the installed driver.
    pub installed_date: String,
    /// Empty for drivers with no newer version.
    pub new_version: String,
    pub new_date: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DriverScanDto {
    pub outdated: Vec<DriverItemDto>,
    pub current: Vec<DriverItemDto>,
    pub ignored: Vec<DriverItemDto>,
    pub scanned_at: u64,
    /// False when Windows Update could not be asked (offline, blocked); then `outdated` may be incomplete.
    pub update_check_ok: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppIconDto {
    pub id: String,
    /// Base64 of a PNG.
    pub png_base64: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSizeDto {
    pub id: String,
    pub size_bytes: u64,
    /// False when measuring stopped early, so the size is a lower bound.
    pub complete: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UninstalledAppDto {
    pub id: String,
    pub name: String,
    pub version: String,
    pub publisher: String,
    /// Unix seconds when the uninstaller was started from HCleaner.
    pub started_at: u64,
    /// Unix seconds when this entry is forgotten.
    pub expires_at: u64,
    /// `finished` (program no longer listed), `still_installed` (cancelled or unfinished).
    pub status: String,
    /// Program folder that still exists after the uninstall (display string), if any.
    pub leftover_path: String,
    pub leftover_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeedUpDto {
    pub processes: Vec<hcleaner_platform::tools::ProcessUsage>,
    pub startup_enabled: usize,
    pub memory_used_bytes: u64,
    pub memory_total_bytes: u64,
    pub uptime_days: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateDto {
    pub id: String,
    pub name: String,
    pub version: String,
    pub available: String,
}
