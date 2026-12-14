//! Uninstaller: lists installed programs and starts a program's own uninstaller.
//! HCleaner removes nothing itself and never runs a "quiet" uninstall behind the user's back.
//! It only remembers which uninstallers it started, for a limited time, and reports (read-only)
//! whether the program folder is still there afterwards.

use crate::dto::{AppIconDto, AppSizeDto, InstalledAppDto, UninstalledAppDto, display};
use crate::{AppService, Result, ServiceError};
use hcleaner_platform::uninstall::{
    InstalledApp, date_from_unix, folder_created_date, location_is_measurable, measure_dir,
};
use hcleaner_platform::usage::usage_for;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// How long an uninstall stays in the "recently uninstalled" list.
pub const RETENTION_DAYS: u64 = 30;
const MAX_ICONS: usize = 64;
const LOG_FILE: &str = "uninstalled.json";
const MEASURE_MAX_ENTRIES: usize = 200_000;
const MEASURE_MAX_TIME: Duration = Duration::from_secs(4);

fn app_id(a: &InstalledApp) -> String {
    format!("{}:{}", a.scope.code(), a.key)
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Record {
    id: String,
    name: String,
    version: String,
    publisher: String,
    location: String,
    started_at: u64,
}

impl AppService {
    fn read_uninstall_log(&self) -> Vec<Record> {
        std::fs::read(self.data_dir.join(LOG_FILE))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    fn write_uninstall_log(&self, records: &[Record]) -> Result<()> {
        let bytes = serde_json::to_vec_pretty(records)
            .map_err(|e| ServiceError::new("io", e.to_string()))?;
        std::fs::create_dir_all(&self.data_dir)
            .map_err(|e| ServiceError::new("io", e.to_string()))?;
        std::fs::write(self.data_dir.join(LOG_FILE), bytes)
            .map_err(|e| ServiceError::new("io", e.to_string()))
    }

    pub fn installed_apps(&self) -> Result<Vec<InstalledAppDto>> {
        let apps = self.apps.list().map_err(|m| ServiceError::new("io", m))?;
        let usage = self.usage.entries();
        let mut v: Vec<InstalledAppDto> = apps
            .iter()
            .map(|a| {
                let measurable = a.size_kb == 0 && location_is_measurable(&a.install_location);
                let (install_date, estimated) = if a.install_date.is_empty() && measurable {
                    match folder_created_date(Path::new(&a.install_location)) {
                        Some(d) => (d, true),
                        None => (String::new(), false),
                    }
                } else {
                    (a.install_date.clone(), false)
                };
                let used = if location_is_measurable(&a.install_location) {
                    usage_for(&usage, &a.install_location)
                } else {
                    None
                };
                InstalledAppDto {
                    id: app_id(a),
                    name: a.name.clone(),
                    version: a.version.clone(),
                    publisher: a.publisher.clone(),
                    install_date,
                    size_bytes: a.size_kb * 1024,
                    scope: a.scope.code().into(),
                    install_date_estimated: estimated,
                    location: a.install_location.clone(),
                    size_measurable: measurable,
                    run_count: used.map(|u| u.0),
                    last_used: used.and_then(|u| u.1).map(date_from_unix),
                }
            })
            .collect();
        v.sort_by_key(|a| a.name.to_lowercase());
        Ok(v)
    }

    /// Icons of listed programs (at most `MAX_ICONS` ids per call). The icon file comes from
    /// the registry's `DisplayIcon`, never from the caller; unknown ids and failures are skipped.
    pub fn app_icons(&self, ids: &[String]) -> Result<Vec<AppIconDto>> {
        let apps = self.apps.list().map_err(|m| ServiceError::new("io", m))?;
        Ok(ids
            .iter()
            .take(MAX_ICONS)
            .filter_map(|id| {
                let app = apps.iter().find(|a| app_id(a) == *id)?;
                let (path, index) = hcleaner_platform::icons::parse_icon_ref(&app.icon)?;
                let png = self.icons.icon_png(&path, index)?;
                Some(AppIconDto {
                    id: id.clone(),
                    png_base64: base64(&png),
                })
            })
            .collect())
    }

    /// Measures the program folder of listed programs that report no size. Read-only and bounded;
    /// the UI calls this after the list is shown.
    pub fn measure_app_sizes(&self) -> Result<Vec<AppSizeDto>> {
        let apps = self.apps.list().map_err(|m| ServiceError::new("io", m))?;
        Ok(apps
            .iter()
            .filter(|a| a.size_kb == 0 && location_is_measurable(&a.install_location))
            .filter_map(|a| {
                let p = Path::new(&a.install_location);
                p.is_dir().then(|| {
                    let m = measure_dir(p, MEASURE_MAX_ENTRIES, MEASURE_MAX_TIME);
                    AppSizeDto {
                        id: app_id(a),
                        size_bytes: m.bytes,
                        complete: m.complete,
                    }
                })
            })
            .collect())
    }

    /// Starts the uninstaller of one listed program (the user confirmed in the UI) and remembers it.
    pub fn start_uninstall(&self, id: &str) -> Result<()> {
        let apps = self.apps.list().map_err(|m| ServiceError::new("io", m))?;
        let app = apps
            .iter()
            .find(|a| app_id(a) == id)
            .ok_or_else(|| ServiceError::new("unknown_item", id))?;
        self.apps
            .launch_uninstaller(app)
            .map_err(|m| ServiceError::new("io", m))?;
        let mut log = self.read_uninstall_log();
        log.retain(|r| r.id != id);
        log.push(Record {
            id: id.to_string(),
            name: app.name.clone(),
            version: app.version.clone(),
            publisher: app.publisher.clone(),
            location: app.install_location.clone(),
            started_at: now_unix(),
        });
        // A failed note must not turn a started uninstaller into an error.
        let _ = self.write_uninstall_log(&log);
        Ok(())
    }

    /// Uninstalls started from HCleaner in the last `RETENTION_DAYS` days, newest first. Older
    /// entries are dropped. HCleaner holds no program files: the entry only carries the
    /// countdown and a read-only look at what is left of the program folder.
    pub fn recently_uninstalled(&self) -> Result<Vec<UninstalledAppDto>> {
        let now = now_unix();
        let ttl = RETENTION_DAYS * 86_400;
        let all = self.read_uninstall_log();
        let kept: Vec<Record> = all
            .iter()
            .filter(|r| r.started_at + ttl > now)
            .cloned()
            .collect();
        if kept.len() != all.len() {
            let _ = self.write_uninstall_log(&kept);
        }
        let listed: Vec<String> = self
            .apps
            .list()
            .map_err(|m| ServiceError::new("io", m))?
            .iter()
            .map(app_id)
            .collect();
        let mut out: Vec<UninstalledAppDto> = kept
            .iter()
            .map(|r| {
                let p = Path::new(&r.location);
                let exists = location_is_measurable(&r.location) && p.is_dir();
                UninstalledAppDto {
                    id: r.id.clone(),
                    name: r.name.clone(),
                    version: r.version.clone(),
                    publisher: r.publisher.clone(),
                    started_at: r.started_at,
                    expires_at: r.started_at + ttl,
                    status: if listed.contains(&r.id) {
                        "still_installed"
                    } else {
                        "finished"
                    }
                    .into(),
                    leftover_path: if exists { display(p) } else { String::new() },
                    leftover_bytes: if exists {
                        measure_dir(p, MEASURE_MAX_ENTRIES, MEASURE_MAX_TIME).bytes
                    } else {
                        0
                    },
                }
            })
            .collect();
        out.sort_by_key(|r| std::cmp::Reverse(r.started_at));
        Ok(out)
    }

    /// Removes one entry from the "recently uninstalled" list (the note only, never files).
    pub fn forget_uninstalled(&self, id: &str) -> Result<()> {
        let mut log = self.read_uninstall_log();
        log.retain(|r| r.id != id);
        self.write_uninstall_log(&log)
    }
}

fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (u32::from(c[0]) << 16)
            | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
            | u32::from(*c.get(2).unwrap_or(&0));
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if c.len() > 2 {
            T[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(test)]
mod base64_tests {
    use super::base64;

    #[test]
    fn encodes_with_padding() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }
}
