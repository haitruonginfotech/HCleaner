//! The application service: the one place where scanning, planning, cleanup, history,
//! exclusions and settings are wired together. The desktop app and the CLI both use it,
//! so they share exactly the same safety logic.

mod drivers;
pub mod dto;
mod dup;
pub mod health;
pub mod settings;
mod startup;
mod tools;
mod uninstall;

use dto::*;
use hcleaner_cleaner::{
    CleanupPlan, CleanupProgress, ExecContext, ItemOutcome, Recycler, SystemRecycler, execute,
};
use hcleaner_core::{CancelToken, RiskLevel, ScanItem, now_unix};
use hcleaner_database::{Database, ScanRecord, ScanRuleRecord};
use hcleaner_platform::{PathResolver, dirs, system};
use hcleaner_rules::{Rule, builtin_rules};
use hcleaner_safety::{ExclusionSet, SafetyPolicy, lexical_absolute};
use hcleaner_scanner::duplicates::{DUPLICATE_RULE_ID, DupReport};
use hcleaner_scanner::{ScanConfig, ScanProgress, ScanReport, Scanner};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

pub use hcleaner_database::{CleanupItemRecord, CleanupRecord, ExclusionRecord};
pub use hcleaner_platform::system::LiveUsage;
pub use health::{HealthItem, HealthReport, HealthStatus};
pub use settings::Settings;

pub const PRODUCT_NAME: &str = "HCleaner";
pub const PUBLISHER: &str = "HAI TRUONG IT";
pub const REPOSITORY: &str = "https://github.com/haitruonginfotech/HCleaner";

/// Error returned to callers: a stable code for translation plus a developer message.
#[derive(Debug, Clone, Serialize, thiserror::Error)]
#[error("{code}: {message}")]
pub struct ServiceError {
    pub code: &'static str,
    pub message: String,
}

impl ServiceError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl From<hcleaner_database::DbError> for ServiceError {
    fn from(e: hcleaner_database::DbError) -> Self {
        Self::new("database", e.to_string())
    }
}

impl From<hcleaner_cleaner::PlanError> for ServiceError {
    fn from(e: hcleaner_cleaner::PlanError) -> Self {
        use hcleaner_cleaner::PlanError::*;
        let code = match e {
            EmptySelection => "empty_selection",
            UnknownItem(_) => "unknown_item",
            ProtectedItem(_) => "protected_item",
            TokenMismatch => "token_mismatch",
        };
        Self::new(code, e.to_string())
    }
}

pub type Result<T> = std::result::Result<T, ServiceError>;

pub struct ServiceOptions {
    pub data_dir: PathBuf,
    pub resolver: PathResolver,
    /// `windows`, `linux`, `macos`: which rules apply.
    pub os: String,
    pub recycler: Box<dyn Recycler>,
    /// Override the built-in rules (tests).
    pub rules: Option<Vec<Rule>>,
    /// Override the protected-path policy (tests).
    pub policy: Option<SafetyPolicy>,
    /// Override the list of running processes (tests); `None` asks the operating system.
    pub running_processes: Option<Vec<String>>,
    /// Override how startup entries are read and changed (tests); `None` uses the system.
    pub startup: Option<Box<dyn hcleaner_platform::startup::StartupBackend>>,
    /// Override how installed programs are read and uninstalled (tests).
    pub apps: Option<Box<dyn hcleaner_platform::uninstall::InstalledAppsBackend>>,
    /// Override Windows shortcuts and winget (tests).
    pub tools: Option<Box<dyn hcleaner_platform::tools::ToolsBackend>>,
    /// Override how program usage (UserAssist) is read (tests).
    pub usage: Option<Box<dyn hcleaner_platform::usage::UsageBackend>>,
    /// Override how drivers are read (tests).
    pub drivers: Option<Box<dyn hcleaner_platform::drivers::DriversBackend>>,
    /// Override how program icons are read (tests).
    pub icons: Option<Box<dyn hcleaner_platform::icons::IconBackend>>,
}

impl ServiceOptions {
    /// Production defaults: real environment, real Recycle Bin, built-in rules.
    pub fn system() -> Self {
        Self {
            data_dir: dirs::app_data_dir(),
            resolver: PathResolver::from_env(),
            os: ScanConfig::current_os().to_string(),
            recycler: Box::new(SystemRecycler),
            rules: None,
            policy: None,
            running_processes: None,
            startup: None,
            apps: None,
            tools: None,
            usage: None,
            drivers: None,
            icons: None,
        }
    }
}

#[derive(Default)]
struct State {
    last_scan: Option<Arc<ScanReport>>,
    last_dups: Option<Arc<DupReport>>,
    /// Plans built from duplicate-finder items (they run under the duplicate policy).
    dup_plans: std::collections::HashSet<String>,
    plans: HashMap<String, Arc<CleanupPlan>>,
    cancel: Option<CancelToken>,
}

pub struct AppService {
    resolver: PathResolver,
    policy: SafetyPolicy,
    /// Policy for the duplicate finder: personal folders are not blanket-protected there.
    dup_policy: SafetyPolicy,
    dup: Mutex<dup::DupState>,
    startup: Box<dyn hcleaner_platform::startup::StartupBackend>,
    apps: Box<dyn hcleaner_platform::uninstall::InstalledAppsBackend>,
    tools: Box<dyn hcleaner_platform::tools::ToolsBackend>,
    usage: Box<dyn hcleaner_platform::usage::UsageBackend>,
    drivers: Box<dyn hcleaner_platform::drivers::DriversBackend>,
    icons: Box<dyn hcleaner_platform::icons::IconBackend>,
    os: String,
    rules: Vec<Rule>,
    recycler: Box<dyn Recycler>,
    data_dir: PathBuf,
    db: Mutex<Database>,
    exclusions: Mutex<ExclusionSet>,
    state: Mutex<State>,
    busy: AtomicBool,
    running_processes: Option<Vec<String>>,
}

struct BusyGuard<'a>(&'a AtomicBool);
impl Drop for BusyGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl AppService {
    pub fn new(opts: ServiceOptions) -> Result<Self> {
        let rules = match opts.rules {
            Some(r) => r,
            None => builtin_rules().map_err(|e| ServiceError::new("rules", e.to_string()))?,
        };
        let policy = opts
            .policy
            .unwrap_or_else(|| SafetyPolicy::for_windows(&opts.resolver));
        let dup_policy = SafetyPolicy::for_duplicates(&opts.resolver);
        let db = Database::open(&opts.data_dir.join("hcleaner.sqlite"))?;
        let mut exclusions = ExclusionSet::new(policy.cmp());
        for e in db.list_exclusions()? {
            exclusions.add(PathBuf::from(e.path));
        }
        let svc = Self {
            resolver: opts.resolver,
            policy,
            dup_policy,
            dup: Mutex::new(dup::DupState::default()),
            startup: opts
                .startup
                .unwrap_or_else(|| Box::new(hcleaner_platform::startup::SystemStartup)),
            tools: opts
                .tools
                .unwrap_or_else(|| Box::new(hcleaner_platform::tools::SystemTools)),
            icons: opts
                .icons
                .unwrap_or_else(|| Box::new(hcleaner_platform::icons::SystemIcons)),
            drivers: opts
                .drivers
                .unwrap_or_else(|| Box::new(hcleaner_platform::drivers::SystemDrivers)),
            usage: opts
                .usage
                .unwrap_or_else(|| Box::new(hcleaner_platform::usage::SystemUsage)),
            apps: opts
                .apps
                .unwrap_or_else(|| Box::new(hcleaner_platform::uninstall::SystemApps)),
            os: opts.os,
            rules,
            recycler: opts.recycler,
            data_dir: opts.data_dir,
            db: Mutex::new(db),
            exclusions: Mutex::new(exclusions),
            state: Mutex::new(State::default()),
            busy: AtomicBool::new(false),
            running_processes: opts.running_processes,
        };
        let retention = svc.settings().history_retention_days;
        let _ = lock(&svc.db).prune(retention, now_unix());
        Ok(svc)
    }

    fn begin(&self) -> Result<BusyGuard<'_>> {
        if self.busy.swap(true, Ordering::SeqCst) {
            return Err(ServiceError::new(
                "busy",
                "another scan or cleanup is already running",
            ));
        }
        Ok(BusyGuard(&self.busy))
    }

    fn rule(&self, id: &str) -> Option<&Rule> {
        self.rules.iter().find(|r| r.id == id)
    }

    fn consequence(&self, rule_id: &str) -> String {
        if rule_id == DUPLICATE_RULE_ID {
            return "duplicate_file".into();
        }
        self.rule(rule_id)
            .map(|r| r.consequence.clone())
            .unwrap_or_default()
    }

    // ---- info -----------------------------------------------------------------------

    pub fn app_info(&self) -> AppInfoDto {
        AppInfoDto {
            name: PRODUCT_NAME,
            publisher: PUBLISHER,
            version: env!("CARGO_PKG_VERSION"),
            repository: REPOSITORY,
            data_dir: dto::display(&self.data_dir),
            database_recovered: lock(&self.db).was_recovered(),
        }
    }

    pub fn system_overview(&self) -> system::SystemOverview {
        system::overview()
    }

    pub fn live_usage(&self) -> system::LiveUsage {
        system::live_usage()
    }

    pub fn disks(&self) -> Vec<system::DiskInfo> {
        system::disks()
    }

    pub fn dashboard(&self) -> Result<DashboardDto> {
        let db = lock(&self.db);
        let last_scan = db.last_scan()?;
        let estimated = last_scan.as_ref().map(|s| ReclaimableDto {
            logical_bytes: s
                .rules
                .iter()
                .filter(|r| {
                    self.rule(&r.rule_id)
                        .is_some_and(|rule| rule.risk == RiskLevel::Safe)
                })
                .map(|r| r.logical_bytes)
                .sum(),
            based_on_scan_unix: s.started_unix,
        });
        Ok(DashboardDto {
            system: system::overview(),
            disks: system::disks(),
            last_scan_unix: last_scan.as_ref().map(|s| s.started_unix),
            last_cleanup: db.last_cleanup()?,
            estimated_reclaimable: estimated,
            recent_cleanups: db.list_cleanups(5, 0)?,
        })
    }

    /// Read-only health assessment: system drive space, memory, uptime and the cleanup
    /// history. Nothing is changed and nothing is cleaned.
    pub fn health_check(&self) -> Result<HealthReport> {
        let (reclaimable, last_cleanup) = {
            let db = lock(&self.db);
            let reclaimable = db.last_scan()?.map(|s| {
                s.rules
                    .iter()
                    .filter(|r| {
                        self.rule(&r.rule_id)
                            .is_some_and(|rule| rule.risk == RiskLevel::Safe)
                    })
                    .map(|r| r.logical_bytes)
                    .sum::<u64>()
            });
            (reclaimable, db.last_cleanup()?.map(|c| c.started_unix))
        };
        let disks = system::disks();
        let usage = system::live_usage();
        let hint = std::env::var("SystemDrive").ok();
        Ok(health::evaluate(&health::HealthInputs {
            disks: &disks,
            system_drive_hint: hint.as_deref(),
            ram_used_bytes: usage.ram_used_bytes,
            ram_total_bytes: usage.ram_total_bytes,
            uptime_secs: system::uptime_secs(),
            reclaimable_bytes: reclaimable,
            last_cleanup_unix: last_cleanup,
            now_unix: now_unix(),
        }))
    }

    // ---- settings -------------------------------------------------------------------

    /// Current settings; unreadable or invalid stored values fall back to the defaults.
    pub fn settings(&self) -> Settings {
        lock(&self.db)
            .get_setting("app")
            .ok()
            .flatten()
            .and_then(|json| serde_json::from_str::<Settings>(&json).ok())
            .filter(|s| s.validate().is_ok())
            .unwrap_or_default()
    }

    pub fn save_settings(&self, s: Settings) -> Result<Settings> {
        s.validate()
            .map_err(|m| ServiceError::new("invalid_settings", m))?;
        let json = serde_json::to_string(&s)
            .map_err(|e| ServiceError::new("invalid_settings", e.to_string()))?;
        lock(&self.db).set_setting("app", &json)?;
        Ok(s)
    }

    pub fn reset_settings(&self) -> Result<Settings> {
        lock(&self.db).reset_settings()?;
        Ok(Settings::default())
    }

    fn running_process_names(&self) -> Vec<String> {
        match &self.running_processes {
            Some(v) => v.iter().map(|s| s.to_lowercase()).collect(),
            None => system::running_process_names(),
        }
    }

    /// Every cleanup rule with live facts (is the program installed, is it running), for
    /// the Custom Clean picker. Read-only.
    pub fn rules_info(&self) -> Vec<RuleInfoDto> {
        let running = self.running_process_names();
        self.rules
            .iter()
            .map(|r| RuleInfoDto {
                id: r.id.clone(),
                name: r.name.clone(),
                application: r.application.clone(),
                description: r.description.clone(),
                category: r.category,
                risk: r.risk,
                default_selected: r.default_selected,
                regenerates: r.regenerates,
                consequence: r.consequence.clone(),
                supported: r.supports_os(&self.os),
                detected: r.detected(&self.resolver),
                blocked_by: r.blocked_by_processes.clone(),
                running: r
                    .blocked_by_processes
                    .iter()
                    .any(|p| running.iter().any(|n| n.eq_ignore_ascii_case(p))),
            })
            .collect()
    }

    // ---- scanning -------------------------------------------------------------------

    /// Runs a read-only scan. Blocks until it finishes or is cancelled with [`Self::cancel`].
    pub fn start_scan(
        &self,
        on_progress: &(dyn Fn(ScanProgressDto) + Sync),
    ) -> Result<ScanResultDto> {
        self.start_scan_rules(None, on_progress)
    }

    /// Like [`Self::start_scan`], but only the listed rules run (`None` = all rules). Used by
    /// Custom Clean. Unknown ids are rejected before anything is scanned.
    pub fn start_scan_rules(
        &self,
        rule_ids: Option<&[String]>,
        on_progress: &(dyn Fn(ScanProgressDto) + Sync),
    ) -> Result<ScanResultDto> {
        let chosen: Vec<Rule>;
        let rules: &[Rule] = match rule_ids {
            None => &self.rules,
            Some([]) => return Err(ServiceError::new("empty_selection", "no rules selected")),
            Some(ids) => {
                if let Some(bad) = ids.iter().find(|id| self.rule(id).is_none()) {
                    return Err(ServiceError::new(
                        "unknown_rule",
                        format!("unknown rule {bad}"),
                    ));
                }
                chosen = self
                    .rules
                    .iter()
                    .filter(|r| ids.contains(&r.id))
                    .cloned()
                    .collect();
                &chosen
            }
        };
        let _guard = self.begin()?;
        let cancel = CancelToken::new();
        lock(&self.state).cancel = Some(cancel.clone());

        let settings = self.settings();
        let cores = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(2);
        let config = ScanConfig {
            os: self.os.clone(),
            workers: settings.workers(cores),
            min_age_days_override: settings.min_file_age_days,
            min_size_bytes: settings.min_file_size_bytes,
            running_processes: self.running_process_names(),
        };
        let exclusions = lock(&self.exclusions).clone();
        let scanner = Scanner {
            rules,
            resolver: &self.resolver,
            policy: &self.policy,
            exclusions: &exclusions,
            config,
        };
        let report = scanner.scan(&cancel, &|p: ScanProgress| {
            on_progress(ScanProgressDto {
                entries_examined: p.entries_examined,
                items_found: p.items_found,
                bytes_found: p.bytes_found,
                rules_done: p.rules_done,
                rules_total: p.rules_total,
            })
        });

        let result = self.scan_dto(&report);
        if !report.cancelled {
            let rec = ScanRecord {
                session_id: report.session_id.clone(),
                started_unix: report.started_unix,
                duration_ms: report.duration_ms,
                cancelled: false,
                entries_examined: report.entries_examined,
                rules: report
                    .rules
                    .iter()
                    .map(|r| ScanRuleRecord {
                        rule_id: r.rule_id.clone(),
                        status: r.status.code().into(),
                        items: r.items,
                        logical_bytes: r.logical_bytes,
                        size_on_disk: r.size_on_disk,
                    })
                    .collect(),
            };
            lock(&self.db).record_scan(&rec)?;
        }
        let mut st = lock(&self.state);
        st.last_scan = Some(Arc::new(report));
        st.cancel = None;
        Ok(result)
    }

    /// Requests cancellation of the running scan or cleanup (no-op when idle).
    pub fn cancel(&self) {
        if let Some(c) = lock(&self.state).cancel.as_ref() {
            c.cancel();
        }
    }

    pub fn is_busy(&self) -> bool {
        self.busy.load(Ordering::SeqCst)
    }

    fn scan_dto(&self, r: &ScanReport) -> ScanResultDto {
        let items: Vec<ScanItemDto> = r
            .items
            .iter()
            .map(|i| ScanItemDto::from_item(i, &self.consequence(&i.rule_id)))
            .collect();
        let totals = ScanTotalsDto {
            items: r.items.len() as u64,
            logical_bytes: r.items.iter().map(|i| i.logical_bytes).sum(),
            size_on_disk: r.items.iter().map(|i| i.size_on_disk).sum(),
            estimated_reclaimable_bytes: r
                .items
                .iter()
                .filter(|i| i.risk == RiskLevel::Safe)
                .map(|i| i.logical_bytes)
                .sum(),
        };
        ScanResultDto {
            session_id: r.session_id.clone(),
            started_unix: r.started_unix,
            duration_ms: r.duration_ms,
            cancelled: r.cancelled,
            entries_examined: r.entries_examined,
            items,
            rules: r
                .rules
                .iter()
                .map(|s| RuleSummaryDto {
                    rule_id: s.rule_id.clone(),
                    name: self
                        .rule(&s.rule_id)
                        .map(|x| x.name.clone())
                        .unwrap_or_default(),
                    status: s.status.code().into(),
                    items: s.items,
                    logical_bytes: s.logical_bytes,
                    size_on_disk: s.size_on_disk,
                    skipped: SkippedDto {
                        too_new: s.skipped.too_new,
                        excluded: s.skipped.excluded,
                        reparse_point: s.skipped.reparse_point,
                        cloud_placeholder: s.skipped.cloud_placeholder,
                        protected: s.skipped.protected,
                        too_small: s.skipped.too_small,
                        unreadable_entries: s.skipped.unreadable_entries,
                    },
                })
                .collect(),
            warnings: r
                .warnings
                .iter()
                .map(|w| WarningDto {
                    rule_id: w.rule_id.clone(),
                    code: w.code.into(),
                    path: w.path.as_deref().map(dto::display),
                })
                .collect(),
            totals,
        }
    }

    /// Results of the last scan held in memory (e.g. after the UI reloads).
    pub fn last_scan_result(&self) -> Option<ScanResultDto> {
        let report = lock(&self.state).last_scan.clone()?;
        Some(self.scan_dto(&report))
    }

    fn scan_item(&self, id: &str) -> Option<ScanItem> {
        let st = lock(&self.state);
        st.last_scan
            .as_ref()
            .and_then(|r| r.items.iter().find(|i| i.id == id))
            .or_else(|| {
                st.last_dups
                    .as_ref()
                    .and_then(|r| r.items.iter().find(|i| i.id == id))
            })
            .cloned()
    }

    /// Where an item lives, for "open file location". The id must come from the last scan.
    pub fn item_path(&self, id: &str) -> Result<PathBuf> {
        self.scan_item(id)
            .map(|i| i.path)
            .ok_or_else(|| ServiceError::new("unknown_item", id))
    }

    pub fn reveal_item(&self, id: &str) -> Result<()> {
        let p = self.item_path(id)?;
        hcleaner_platform::shell::reveal_in_file_manager(&p)
            .map_err(|e| ServiceError::new("io", e.to_string()))
    }

    // ---- cleanup --------------------------------------------------------------------

    /// Builds the immutable cleanup preview for the selected scan item ids.
    pub fn preview_cleanup(&self, selected_ids: &[String], dry_run: bool) -> Result<PlanDto> {
        let dups = lock(&self.state)
            .last_dups
            .clone()
            .filter(|d| d.items.iter().any(|i| selected_ids.contains(&i.id)));
        let plan = if let Some(d) = &dups {
            Self::check_keeps_a_copy(d, selected_ids)?;
            CleanupPlan::build(&d.items, selected_ids, dry_run)?
        } else {
            let report = lock(&self.state)
                .last_scan
                .clone()
                .ok_or_else(|| ServiceError::new("no_scan", "run a scan first"))?;
            CleanupPlan::build(&report.items, selected_ids, dry_run)?
        };
        let dto = PlanDto {
            plan_id: plan.plan_id().to_string(),
            token: plan.hash().to_string(),
            dry_run,
            created_unix: plan.created_unix(),
            items: plan
                .items()
                .iter()
                .map(|i| PlanItemDto {
                    id: i.id.clone(),
                    rule_id: i.rule_id.clone(),
                    path: dto::display(&i.path),
                    is_dir: i.kind == hcleaner_core::EntryKind::Directory,
                    logical_bytes: i.logical_bytes,
                    size_on_disk: i.size_on_disk,
                    file_count: i.file_count,
                    risk: i.risk,
                    regenerates: i.regenerates,
                    consequence: self.consequence(&i.rule_id),
                })
                .collect(),
            total_items: plan.totals().items,
            total_files: plan.totals().files,
            logical_bytes: plan.totals().logical_bytes,
            size_on_disk: plan.totals().size_on_disk,
            regenerable_bytes: plan.totals().regenerable_bytes,
            review_required_items: plan.totals().review_required_items,
        };
        let mut st = lock(&self.state);
        if dups.is_some() {
            st.dup_plans.insert(plan.plan_id().to_string());
        }
        st.plans.insert(plan.plan_id().to_string(), Arc::new(plan));
        Ok(dto)
    }

    pub fn discard_plan(&self, plan_id: &str) {
        let mut st = lock(&self.state);
        st.plans.remove(plan_id);
        st.dup_plans.remove(plan_id);
    }

    /// Executes a previewed plan after explicit confirmation (`token` from the preview).
    pub fn execute_cleanup(
        &self,
        plan_id: &str,
        token: &str,
        on_progress: &(dyn Fn(CleanupProgressDto) + Sync),
    ) -> Result<CleanupResultDto> {
        let plan = lock(&self.state)
            .plans
            .get(plan_id)
            .cloned()
            .ok_or_else(|| ServiceError::new("unknown_plan", plan_id))?;
        let confirmed = plan.confirm(token)?;
        let is_dup = lock(&self.state).dup_plans.contains(plan_id);
        let _guard = self.begin()?;
        if is_dup {
            let report = lock(&self.state)
                .last_dups
                .clone()
                .ok_or_else(|| ServiceError::new("no_scan", "run a scan first"))?;
            self.check_keepers(&report, &plan)?;
        }
        let cancel = CancelToken::new();
        lock(&self.state).cancel = Some(cancel.clone());

        let exclusions = lock(&self.exclusions).clone();
        let free = |p: &Path| system::free_space_for(p);
        let ctx = ExecContext {
            policy: if is_dup {
                &self.dup_policy
            } else {
                &self.policy
            },
            exclusions: &exclusions,
            recycler: self.recycler.as_ref(),
            cancel: &cancel,
            free_space: &free,
        };
        let result = execute(&confirmed, &ctx, &|p: CleanupProgress| {
            on_progress(CleanupProgressDto {
                done: p.done,
                total: p.total,
                recycled_bytes: p.recycled_bytes,
            })
        });

        // History (paths are redacted: the profile folder becomes %USERPROFILE%).
        let profile = self.resolver.var("USERPROFILE").map(dto::display);
        let rec = CleanupRecord {
            id: result.plan_id.clone(),
            started_unix: result.started_unix,
            duration_ms: result.duration_ms,
            dry_run: result.dry_run,
            cancelled: result.cancelled,
            recycled_items: result.totals.recycled_items,
            recycled_bytes: result.totals.recycled_bytes,
            recycled_files: result.totals.recycled_files,
            would_recycle_items: result.totals.would_recycle_items,
            would_recycle_bytes: result.totals.would_recycle_bytes,
            skipped_items: result.totals.skipped_items,
            failed_items: result.totals.failed_items,
            cancelled_items: result.totals.cancelled_items,
        };
        let items: Vec<CleanupItemRecord> = result
            .items
            .iter()
            .map(|i| {
                let (outcome, detail) = outcome_parts(&i.outcome);
                CleanupItemRecord {
                    rule_id: i.rule_id.clone(),
                    display_path: redact(&dto::display(&i.path), profile.as_deref()),
                    logical_bytes: i.logical_bytes,
                    file_count: i.file_count,
                    outcome: outcome.into(),
                    detail,
                }
            })
            .collect();
        lock(&self.db).record_cleanup(&rec, &items)?;

        // Items that really moved are gone from the held scan; drop them so the UI cannot
        // select them again. Everything else stays available.
        {
            let recycled: Vec<&str> = result
                .items
                .iter()
                .filter(|i| i.outcome == ItemOutcome::Recycled)
                .map(|i| i.item_id.as_str())
                .collect();
            let mut st = lock(&self.state);
            if let Some(old) = st.last_scan.take() {
                let mut next = (*old).clone();
                next.items.retain(|i| !recycled.contains(&i.id.as_str()));
                st.last_scan = Some(Arc::new(next));
            }
            if let Some(old) = st.last_dups.take() {
                st.last_dups = Some(Arc::new(dup::prune(&old, &recycled)));
            }
            st.plans.remove(plan_id);
            st.dup_plans.remove(plan_id);
            st.cancel = None;
        }

        Ok(CleanupResultDto {
            plan_id: result.plan_id,
            dry_run: result.dry_run,
            started_unix: result.started_unix,
            duration_ms: result.duration_ms,
            cancelled: result.cancelled,
            recycled_items: result.totals.recycled_items,
            recycled_bytes: result.totals.recycled_bytes,
            recycled_files: result.totals.recycled_files,
            would_recycle_items: result.totals.would_recycle_items,
            would_recycle_bytes: result.totals.would_recycle_bytes,
            skipped_items: result.totals.skipped_items,
            failed_items: result.totals.failed_items,
            cancelled_items: result.totals.cancelled_items,
            items: result
                .items
                .iter()
                .map(|i| {
                    let (outcome, detail) = outcome_parts(&i.outcome);
                    let reason = match &i.outcome {
                        ItemOutcome::Skipped(r) => Some(r.code().to_string()),
                        _ => None,
                    };
                    ItemResultDto {
                        item_id: i.item_id.clone(),
                        rule_id: i.rule_id.clone(),
                        path: dto::display(&i.path),
                        logical_bytes: i.logical_bytes,
                        file_count: i.file_count,
                        outcome: outcome.into(),
                        reason,
                        detail,
                    }
                })
                .collect(),
            free_space: result
                .free_space
                .iter()
                .map(|c| FreeSpaceDto {
                    root: dto::display(&c.root),
                    before: c.before,
                    after: c.after,
                })
                .collect(),
        })
    }

    // ---- exclusions -----------------------------------------------------------------

    pub fn exclusions(&self) -> Result<Vec<ExclusionRecord>> {
        Ok(lock(&self.db).list_exclusions()?)
    }

    /// Excludes scan items (by id) from this and every future scan. Returns the ids hidden.
    pub fn exclude_items(&self, ids: &[String]) -> Result<Vec<String>> {
        let mut hidden = Vec::new();
        for id in ids {
            let item = self
                .scan_item(id)
                .ok_or_else(|| ServiceError::new("unknown_item", id.clone()))?;
            let kind = if item.kind == hcleaner_core::EntryKind::Directory {
                "folder"
            } else {
                "file"
            };
            lock(&self.db).add_exclusion(&dto::display(&item.real_path), kind)?;
            lock(&self.exclusions).add(item.real_path.clone());
            hidden.push(item.id);
        }
        let mut st = lock(&self.state);
        if let Some(old) = st.last_scan.take() {
            let mut next = (*old).clone();
            next.items.retain(|i| !hidden.contains(&i.id));
            st.last_scan = Some(Arc::new(next));
        }
        Ok(hidden)
    }

    /// Adds an exclusion chosen by the user (absolute path, validated). Exclusions only ever
    /// *protect* data, so accepting a user path here is safe.
    pub fn add_exclusion(&self, path: &str) -> Result<()> {
        let p =
            lexical_absolute(Path::new(path)).map_err(|c| ServiceError::new("invalid_path", c))?;
        let kind = if p.is_dir() { "folder" } else { "file" };
        lock(&self.db).add_exclusion(&dto::display(&p), kind)?;
        lock(&self.exclusions).add(p);
        Ok(())
    }

    pub fn remove_exclusion(&self, path: &str) -> Result<()> {
        lock(&self.db).remove_exclusion(path)?;
        lock(&self.exclusions).remove(Path::new(path));
        Ok(())
    }

    // ---- history --------------------------------------------------------------------

    pub fn history(&self, limit: u32, offset: u32) -> Result<Vec<CleanupRecord>> {
        Ok(lock(&self.db).list_cleanups(limit.clamp(1, 500), offset)?)
    }

    pub fn history_items(&self, session_id: &str) -> Result<Vec<CleanupItemRecord>> {
        Ok(lock(&self.db).cleanup_items(session_id)?)
    }

    pub fn clear_history(&self) -> Result<()> {
        Ok(lock(&self.db).clear_history()?)
    }
}

fn outcome_parts(o: &ItemOutcome) -> (&'static str, Option<String>) {
    match o {
        ItemOutcome::Recycled => ("recycled", None),
        ItemOutcome::WouldRecycle => ("would_recycle", None),
        ItemOutcome::Skipped(r) => ("skipped", Some(r.code().to_string())),
        ItemOutcome::Failed(m) => ("failed", Some(m.clone())),
        ItemOutcome::Cancelled => ("cancelled", None),
    }
}

/// Replaces the user profile folder with `%USERPROFILE%` so history does not keep the user name.
fn redact(path: &str, profile: Option<&str>) -> String {
    match profile {
        Some(p)
            if !p.is_empty()
                && path.len() >= p.len()
                && path[..p.len()].eq_ignore_ascii_case(p) =>
        {
            format!("%USERPROFILE%{}", &path[p.len()..])
        }
        _ => path.to_string(),
    }
}

#[cfg(test)]
mod tests;
