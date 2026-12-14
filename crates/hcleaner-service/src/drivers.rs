//! Driver Updater: read-only scan of installed drivers and the updates Windows Update offers.
//! HCleaner never downloads or installs a driver; the UI sends the user to Windows Update
//! (optional updates) and to Device Manager (rollback). The only thing it stores is a list of
//! driver ids the user chose to ignore.

use crate::dto::{DriverItemDto, DriverScanDto};
use crate::{AppService, Result, ServiceError};
use hcleaner_platform::drivers::{DriverUpdate, InstalledDriver, category, update_matches};
use std::time::{SystemTime, UNIX_EPOCH};

const IGNORE_FILE: &str = "ignored-drivers.json";

/// FNV-1a, so ids stay the same between runs (needed for the ignore list).
fn stable_id(text: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.to_lowercase().bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

fn valid_id(id: &str) -> bool {
    id.len() == 16
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

impl AppService {
    fn read_ignored_drivers(&self) -> Vec<String> {
        std::fs::read(self.data_dir.join(IGNORE_FILE))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    fn write_ignored_drivers(&self, ids: &[String]) -> Result<()> {
        let bytes =
            serde_json::to_vec_pretty(ids).map_err(|e| ServiceError::new("io", e.to_string()))?;
        std::fs::create_dir_all(&self.data_dir)
            .map_err(|e| ServiceError::new("io", e.to_string()))?;
        std::fs::write(self.data_dir.join(IGNORE_FILE), bytes)
            .map_err(|e| ServiceError::new("io", e.to_string()))
    }

    /// Reads installed drivers and asks Windows Update which driver updates exist. Slow (it
    /// talks to Windows Update): the UI runs it only when the user presses Scan.
    pub fn scan_drivers(&self) -> Result<DriverScanDto> {
        let installed = self
            .drivers
            .installed()
            .map_err(|m| ServiceError::new("io", m))?;
        let (updates, ok) = match self.drivers.available() {
            Ok(u) => (u, true),
            Err(_) => (Vec::new(), false),
        };
        let mut used = vec![false; updates.len()];
        let mut outdated: Vec<DriverItemDto> = Vec::new();
        let mut current: Vec<DriverItemDto> = Vec::new();
        for d in &installed {
            let hit = updates
                .iter()
                .position(|u| update_matches(&d.device_id, &u.hardware_id));
            if let Some(i) = hit {
                used[i] = true;
            }
            let item = installed_item(d, hit.map(|i| &updates[i]));
            if hit.is_some() {
                outdated.push(item)
            } else {
                current.push(item)
            }
        }
        // Offered updates for hardware that is not in the installed list (new or unmatched).
        for (u, _) in updates.iter().zip(&used).filter(|(_, u)| !**u) {
            outdated.push(DriverItemDto {
                id: stable_id(&u.title),
                name: if u.model.is_empty() {
                    u.title.clone()
                } else {
                    u.model.clone()
                },
                category: category(&u.class).into(),
                manufacturer: u.manufacturer.clone(),
                installed_version: String::new(),
                installed_date: String::new(),
                new_version: u.version.clone(),
                new_date: u.date.clone(),
            });
        }
        let ignore = self.read_ignored_drivers();
        let (mut ignored, mut outdated): (Vec<_>, Vec<_>) =
            outdated.into_iter().partition(|i| ignore.contains(&i.id));
        let (ign_cur, mut current): (Vec<_>, Vec<_>) =
            current.into_iter().partition(|i| ignore.contains(&i.id));
        ignored.extend(ign_cur);
        for list in [&mut outdated, &mut current, &mut ignored] {
            list.sort_by(|a, b| {
                (&a.category, a.name.to_lowercase()).cmp(&(&b.category, b.name.to_lowercase()))
            });
        }
        Ok(DriverScanDto {
            outdated,
            current,
            ignored,
            scanned_at: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0),
            update_check_ok: ok,
        })
    }

    /// Hides a driver from the lists (stored only as an id). Nothing on the PC changes.
    pub fn ignore_driver(&self, id: &str) -> Result<()> {
        if !valid_id(id) {
            return Err(ServiceError::new("unknown_item", id));
        }
        let mut ids = self.read_ignored_drivers();
        if !ids.iter().any(|i| i == id) {
            ids.push(id.to_string());
        }
        self.write_ignored_drivers(&ids)
    }

    pub fn unignore_driver(&self, id: &str) -> Result<()> {
        let mut ids = self.read_ignored_drivers();
        ids.retain(|i| i != id);
        self.write_ignored_drivers(&ids)
    }
}

fn installed_item(d: &InstalledDriver, u: Option<&DriverUpdate>) -> DriverItemDto {
    DriverItemDto {
        id: stable_id(&d.device_id),
        name: d.name.clone(),
        category: category(&d.class).into(),
        manufacturer: d.manufacturer.clone(),
        installed_version: d.version.clone(),
        installed_date: d.date.clone(),
        new_version: u.map(|u| u.version.clone()).unwrap_or_default(),
        new_date: u.map(|u| u.date.clone()).unwrap_or_default(),
    }
}
