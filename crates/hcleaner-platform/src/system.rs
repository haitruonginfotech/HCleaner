//! Real system information (no estimated or invented values).

use serde::Serialize;
use sysinfo::{DiskKind, Disks, ProcessesToUpdate, System};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemOverview {
    pub computer_name: Option<String>,
    pub os_name: Option<String>,
    pub os_version: Option<String>,
    pub os_build: Option<String>,
    pub cpu_model: Option<String>,
    pub cpu_logical_cores: usize,
    pub ram_total_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveUsage {
    pub cpu_percent: f32,
    pub ram_used_bytes: u64,
    pub ram_total_bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskInfo {
    pub name: String,
    pub mount_point: String,
    pub file_system: String,
    /// `ssd`, `hdd` or `unknown` (the OS did not say).
    pub kind: String,
    pub removable: bool,
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub used_bytes: u64,
}

pub fn overview() -> SystemOverview {
    let sys = System::new().ok().map(|mut s| {
        s.refresh_cpu_all();
        s.refresh_memory();
        s
    });
    let cpu_model = sys
        .as_ref()
        .and_then(|s| s.cpus().first().map(|c| c.brand().trim().to_string()))
        .filter(|s| !s.is_empty());
    SystemOverview {
        computer_name: System::host_name().ok(),
        os_name: System::name().ok(),
        os_version: System::long_os_version()
            .or_else(|_| System::os_version())
            .ok(),
        os_build: System::kernel_version().ok(),
        cpu_model,
        cpu_logical_cores: sys.as_ref().map(|s| s.cpus().len()).unwrap_or(0),
        ram_total_bytes: sys.as_ref().map(|s| s.total_memory()).unwrap_or(0),
    }
}

/// Samples CPU usage over a short window (CPU usage needs two samples).
pub fn live_usage() -> LiveUsage {
    let Ok(mut sys) = System::new() else {
        return LiveUsage {
            cpu_percent: 0.0,
            ram_used_bytes: 0,
            ram_total_bytes: 0,
        };
    };
    sys.refresh_cpu_usage();
    std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
    sys.refresh_cpu_usage();
    sys.refresh_memory();
    LiveUsage {
        cpu_percent: sys.global_cpu_usage(),
        ram_used_bytes: sys.used_memory(),
        ram_total_bytes: sys.total_memory(),
    }
}

/// Lower-case executable names of the running processes (sorted, de-duplicated). Used to ask
/// the user to close a browser before its cache is offered for cleanup.
pub fn running_process_names() -> Vec<String> {
    let Ok(mut sys) = System::new() else {
        return Vec::new();
    };
    sys.refresh_processes(ProcessesToUpdate::All, true);
    let mut names: Vec<String> = sys
        .processes()
        .values()
        .map(|p| p.name().to_string_lossy().to_lowercase())
        .collect();
    names.sort();
    names.dedup();
    names
}

/// Seconds since the operating system booted.
pub fn uptime_secs() -> u64 {
    System::uptime().unwrap_or(0)
}

pub fn disks() -> Vec<DiskInfo> {
    let Ok(disks) = Disks::new_with_refreshed_list() else {
        return Vec::new();
    };
    disks
        .iter()
        .map(|d| {
            let total = d.total_space();
            let avail = d.available_space();
            DiskInfo {
                name: d.name().to_string_lossy().into_owned(),
                mount_point: d.mount_point().to_string_lossy().into_owned(),
                file_system: d.file_system().to_string_lossy().into_owned(),
                kind: match d.kind() {
                    DiskKind::SSD => "ssd",
                    DiskKind::HDD => "hdd",
                    _ => "unknown",
                }
                .to_string(),
                removable: d.is_removable(),
                total_bytes: total,
                available_bytes: avail,
                used_bytes: total.saturating_sub(avail),
            }
        })
        .collect()
}

/// Free bytes on the disk that holds `path` (longest matching mount point).
pub fn free_space_for(path: &std::path::Path) -> Option<u64> {
    let disks = Disks::new_with_refreshed_list().ok()?;
    disks
        .iter()
        .filter(|d| path.starts_with(d.mount_point()))
        .max_by_key(|d| d.mount_point().as_os_str().len())
        .map(|d| d.available_space())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overview_reports_memory() {
        let o = overview();
        assert!(o.ram_total_bytes > 0);
        assert!(o.cpu_logical_cores > 0);
    }

    #[test]
    fn disks_have_consistent_numbers() {
        for d in disks() {
            assert_eq!(
                d.used_bytes,
                d.total_bytes.saturating_sub(d.available_bytes)
            );
        }
    }
}
