//! Health Check: a read-only assessment of the machine. It only reads numbers that the
//! operating system and HCleaner's own history already provide; it never changes anything.
//! The evaluation is a pure function so every threshold is covered by tests.

use hcleaner_platform::system::DiskInfo;
use serde::Serialize;

pub const GIB: u64 = 1024 * 1024 * 1024;

/// Free space on the system drive (percent) below which a warning / critical is raised.
pub const DISK_FREE_WARN_PERCENT: f64 = 15.0;
pub const DISK_FREE_CRITICAL_PERCENT: f64 = 5.0;
/// Memory in use (percent) above which a warning / critical is raised.
pub const MEMORY_WARN_PERCENT: f64 = 85.0;
pub const MEMORY_CRITICAL_PERCENT: f64 = 95.0;
/// Days without a restart after which a restart is suggested.
pub const UPTIME_WARN_DAYS: u64 = 14;
/// Safe-to-clean data found by the last scan above which a warning is raised.
pub const RECLAIMABLE_WARN_BYTES: u64 = GIB;
/// Days since the last real cleanup after which an informational hint is shown.
pub const CLEANUP_STALE_DAYS: u64 = 30;

const PENALTY_WARNING: u32 = 10;
const PENALTY_CRITICAL: u32 = 25;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum HealthStatus {
    Ok,
    /// A hint that does not lower the score.
    Info,
    Warning,
    Critical,
}

/// One check. The UI builds the sentence from `id` + `status` and the numbers, so the text
/// is translated on the front end.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HealthItem {
    pub id: &'static str,
    pub status: HealthStatus,
    pub percent: Option<f64>,
    pub bytes: Option<u64>,
    pub bytes_total: Option<u64>,
    pub days: Option<u64>,
    pub drive: Option<String>,
    /// Where the user can act: `quick_clean` or `restart`. Nothing is done automatically.
    pub action: Option<&'static str>,
}

impl HealthItem {
    fn new(id: &'static str, status: HealthStatus) -> Self {
        Self {
            id,
            status,
            percent: None,
            bytes: None,
            bytes_total: None,
            days: None,
            drive: None,
            action: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthReport {
    /// 0-100. Starts at 100; each warning costs 10 and each critical finding 25.
    pub score: u8,
    pub checks: Vec<HealthItem>,
    pub generated_unix: i64,
}

pub struct HealthInputs<'a> {
    pub disks: &'a [DiskInfo],
    /// The drive Windows runs from, such as `C:` (from `%SystemDrive%`), when known.
    pub system_drive_hint: Option<&'a str>,
    pub ram_used_bytes: u64,
    pub ram_total_bytes: u64,
    pub uptime_secs: u64,
    /// Safe-to-clean bytes from the last scan; `None` when no scan has been run.
    pub reclaimable_bytes: Option<u64>,
    /// Start time of the last real (not dry-run) cleanup.
    pub last_cleanup_unix: Option<i64>,
    pub now_unix: i64,
}

/// Picks the disk that holds the operating system: the hinted drive, else `/`, else the
/// largest fixed disk.
pub fn select_system_disk<'a>(disks: &'a [DiskInfo], hint: Option<&str>) -> Option<&'a DiskInfo> {
    if let Some(h) = hint.map(str::trim).filter(|h| !h.is_empty()) {
        let h = h.trim_end_matches(['\\', '/']).to_lowercase();
        if let Some(d) = disks
            .iter()
            .find(|d| d.mount_point.trim_end_matches(['\\', '/']).to_lowercase() == h)
        {
            return Some(d);
        }
    }
    if let Some(d) = disks.iter().find(|d| d.mount_point == "/") {
        return Some(d);
    }
    disks
        .iter()
        .filter(|d| !d.removable && d.total_bytes > 0)
        .max_by_key(|d| d.total_bytes)
}

pub fn evaluate(i: &HealthInputs) -> HealthReport {
    let mut checks = Vec::new();

    if let Some(d) = select_system_disk(i.disks, i.system_drive_hint)
        && d.total_bytes > 0
    {
        let free = d.available_bytes as f64 / d.total_bytes as f64 * 100.0;
        let status = if free < DISK_FREE_CRITICAL_PERCENT {
            HealthStatus::Critical
        } else if free < DISK_FREE_WARN_PERCENT {
            HealthStatus::Warning
        } else {
            HealthStatus::Ok
        };
        let mut c = HealthItem::new("disk_space", status);
        c.percent = Some(free);
        c.bytes = Some(d.available_bytes);
        c.bytes_total = Some(d.total_bytes);
        c.drive = Some(d.mount_point.clone());
        if status != HealthStatus::Ok {
            c.action = Some("quick_clean");
        }
        checks.push(c);

        if d.kind == "hdd" {
            let mut k = HealthItem::new("disk_type", HealthStatus::Info);
            k.drive = Some(d.mount_point.clone());
            checks.push(k);
        }
    }

    if i.ram_total_bytes > 0 {
        let used = i.ram_used_bytes as f64 / i.ram_total_bytes as f64 * 100.0;
        let status = if used > MEMORY_CRITICAL_PERCENT {
            HealthStatus::Critical
        } else if used > MEMORY_WARN_PERCENT {
            HealthStatus::Warning
        } else {
            HealthStatus::Ok
        };
        let mut c = HealthItem::new("memory", status);
        c.percent = Some(used);
        c.bytes = Some(i.ram_used_bytes);
        c.bytes_total = Some(i.ram_total_bytes);
        checks.push(c);
    }

    let days_up = i.uptime_secs / 86_400;
    let mut up = HealthItem::new(
        "uptime",
        if days_up >= UPTIME_WARN_DAYS {
            HealthStatus::Warning
        } else {
            HealthStatus::Ok
        },
    );
    up.days = Some(days_up);
    if up.status != HealthStatus::Ok {
        up.action = Some("restart");
    }
    checks.push(up);

    let mut rec = match i.reclaimable_bytes {
        None => HealthItem::new("reclaimable", HealthStatus::Info),
        Some(b) if b >= RECLAIMABLE_WARN_BYTES => {
            HealthItem::new("reclaimable", HealthStatus::Warning)
        }
        Some(_) => HealthItem::new("reclaimable", HealthStatus::Ok),
    };
    rec.bytes = i.reclaimable_bytes;
    if rec.status != HealthStatus::Ok {
        rec.action = Some("quick_clean");
    }
    checks.push(rec);

    let mut last = match i.last_cleanup_unix {
        None => HealthItem::new("last_cleanup", HealthStatus::Info),
        Some(t) => {
            let days = (i.now_unix - t).max(0) as u64 / 86_400;
            let mut c = HealthItem::new(
                "last_cleanup",
                if days >= CLEANUP_STALE_DAYS {
                    HealthStatus::Info
                } else {
                    HealthStatus::Ok
                },
            );
            c.days = Some(days);
            c
        }
    };
    if last.status == HealthStatus::Info {
        last.action = Some("quick_clean");
    }
    checks.push(last);

    let penalty: u32 = checks
        .iter()
        .map(|c| match c.status {
            HealthStatus::Warning => PENALTY_WARNING,
            HealthStatus::Critical => PENALTY_CRITICAL,
            _ => 0,
        })
        .sum();
    HealthReport {
        score: 100u32.saturating_sub(penalty).min(100) as u8,
        checks,
        generated_unix: i.now_unix,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn disk(mount: &str, total: u64, avail: u64) -> DiskInfo {
        DiskInfo {
            name: "d".into(),
            mount_point: mount.into(),
            file_system: "NTFS".into(),
            kind: "ssd".into(),
            removable: false,
            total_bytes: total,
            available_bytes: avail,
            used_bytes: total - avail,
        }
    }

    fn base(disks: &[DiskInfo]) -> HealthInputs<'_> {
        HealthInputs {
            disks,
            system_drive_hint: Some("C:"),
            ram_used_bytes: 4 * GIB,
            ram_total_bytes: 16 * GIB,
            uptime_secs: 86_400,
            reclaimable_bytes: Some(10),
            last_cleanup_unix: Some(1_000_000),
            now_unix: 1_000_000 + 86_400,
        }
    }

    fn find<'a>(r: &'a HealthReport, id: &str) -> &'a HealthItem {
        r.checks.iter().find(|c| c.id == id).unwrap()
    }

    #[test]
    fn healthy_machine_scores_100_with_no_actions() {
        let disks = [disk("C:\\", 500 * GIB, 300 * GIB)];
        let r = evaluate(&base(&disks));
        assert_eq!(r.score, 100);
        assert!(r.checks.iter().all(|c| c.action.is_none()));
        assert!(r.checks.iter().all(|c| c.status == HealthStatus::Ok));
    }

    #[test]
    fn disk_thresholds() {
        for (avail_pct, want) in [
            (50, HealthStatus::Ok),
            (15, HealthStatus::Ok),
            (14, HealthStatus::Warning),
            (5, HealthStatus::Warning),
            (4, HealthStatus::Critical),
        ] {
            let disks = [disk("C:\\", 100 * GIB, avail_pct * GIB)];
            let r = evaluate(&base(&disks));
            assert_eq!(find(&r, "disk_space").status, want, "{avail_pct}% free");
        }
        let disks = [disk("C:\\", 100 * GIB, 3 * GIB)];
        let r = evaluate(&base(&disks));
        let c = find(&r, "disk_space");
        assert_eq!(c.action, Some("quick_clean"));
        assert_eq!(c.drive.as_deref(), Some("C:\\"));
        assert_eq!(r.score, 75);
    }

    #[test]
    fn memory_thresholds() {
        let disks = [disk("C:\\", 100 * GIB, 90 * GIB)];
        for (used, want) in [
            (8, HealthStatus::Ok),
            (13, HealthStatus::Ok),
            (14, HealthStatus::Warning),
            (15, HealthStatus::Warning),
            (16, HealthStatus::Critical),
        ] {
            let mut i = base(&disks);
            i.ram_used_bytes = used * GIB;
            assert_eq!(
                find(&evaluate(&i), "memory").status,
                want,
                "{used} GiB of 16"
            );
        }
        let mut i = base(&disks);
        i.ram_total_bytes = 0;
        assert!(evaluate(&i).checks.iter().all(|c| c.id != "memory"));
    }

    #[test]
    fn long_uptime_suggests_restart() {
        let disks = [disk("C:\\", 100 * GIB, 90 * GIB)];
        let mut i = base(&disks);
        i.uptime_secs = 13 * 86_400 + 86_399;
        assert_eq!(find(&evaluate(&i), "uptime").status, HealthStatus::Ok);
        i.uptime_secs = 14 * 86_400;
        let r = evaluate(&i);
        assert_eq!(find(&r, "uptime").status, HealthStatus::Warning);
        assert_eq!(find(&r, "uptime").action, Some("restart"));
        assert_eq!(find(&r, "uptime").days, Some(14));
    }

    #[test]
    fn reclaimable_and_history_hints() {
        let disks = [disk("C:\\", 100 * GIB, 90 * GIB)];
        let mut i = base(&disks);
        i.reclaimable_bytes = None;
        i.last_cleanup_unix = None;
        let r = evaluate(&i);
        assert_eq!(find(&r, "reclaimable").status, HealthStatus::Info);
        assert_eq!(find(&r, "last_cleanup").status, HealthStatus::Info);
        assert_eq!(r.score, 100, "hints never lower the score");

        i.reclaimable_bytes = Some(GIB);
        assert_eq!(
            find(&evaluate(&i), "reclaimable").status,
            HealthStatus::Warning
        );
        i.reclaimable_bytes = Some(GIB - 1);
        assert_eq!(find(&evaluate(&i), "reclaimable").status, HealthStatus::Ok);

        i.last_cleanup_unix = Some(0);
        i.now_unix = 30 * 86_400;
        let r = evaluate(&i);
        assert_eq!(find(&r, "last_cleanup").status, HealthStatus::Info);
        assert_eq!(find(&r, "last_cleanup").days, Some(30));
        i.now_unix = 29 * 86_400;
        assert_eq!(find(&evaluate(&i), "last_cleanup").status, HealthStatus::Ok);
    }

    #[test]
    fn score_is_clamped_and_sums_penalties() {
        let disks = [disk("C:\\", 100 * GIB, GIB)]; // critical: -25
        let mut i = base(&disks);
        i.ram_used_bytes = 16 * GIB; // critical: -25
        i.uptime_secs = 30 * 86_400; // warning: -10
        i.reclaimable_bytes = Some(5 * GIB); // warning: -10
        let r = evaluate(&i);
        assert_eq!(r.score, 30);
    }

    #[test]
    fn system_disk_selection() {
        let disks = [
            disk("D:\\", 900 * GIB, 100 * GIB),
            disk("C:\\", 400 * GIB, 100 * GIB),
        ];
        assert_eq!(
            select_system_disk(&disks, Some("c:")).unwrap().mount_point,
            "C:\\"
        );
        assert_eq!(
            select_system_disk(&disks, Some("C:\\"))
                .unwrap()
                .mount_point,
            "C:\\"
        );
        // unknown hint falls back to the largest fixed disk
        assert_eq!(
            select_system_disk(&disks, Some("Z:")).unwrap().mount_point,
            "D:\\"
        );
        assert_eq!(
            select_system_disk(&disks, None).unwrap().mount_point,
            "D:\\"
        );
        let unix = [disk("/mnt/x", 900 * GIB, 1), disk("/", 100 * GIB, 50 * GIB)];
        assert_eq!(select_system_disk(&unix, None).unwrap().mount_point, "/");
        assert!(select_system_disk(&[], Some("C:")).is_none());
        let mut usb = disk("E:\\", 900 * GIB, 1);
        usb.removable = true;
        assert!(select_system_disk(&[usb], None).is_none());
    }

    #[test]
    fn hdd_system_drive_gets_an_informational_note() {
        let mut d = disk("C:\\", 500 * GIB, 400 * GIB);
        d.kind = "hdd".into();
        let disks = [d];
        let r = evaluate(&base(&disks));
        assert_eq!(find(&r, "disk_type").status, HealthStatus::Info);
        assert_eq!(r.score, 100);
    }
}
