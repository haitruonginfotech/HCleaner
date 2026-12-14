//! Advisory tools: Speed Up PC, Optimizer / Driver shortcuts and Software Updater.
//! HCleaner only reports and opens Windows pages; it never boosts RAM, stops services, installs
//! drivers or changes settings by itself.

use crate::dto::{AppUpdateDto, SpeedUpDto};
use crate::{AppService, Result, ServiceError};
use hcleaner_platform::tools::{Target, WINGET_MISSING};

fn tool_err(m: String) -> ServiceError {
    if m == WINGET_MISSING {
        ServiceError::new("winget_missing", m)
    } else {
        ServiceError::new("io", m)
    }
}

impl AppService {
    /// Read-only snapshot used by the Speed Up PC page.
    pub fn speedup_report(&self) -> Result<SpeedUpDto> {
        let usage = hcleaner_platform::system::live_usage();
        let startup_enabled = self
            .startup
            .list()
            .map(|v| v.iter().filter(|e| e.enabled).count())
            .unwrap_or(0);
        Ok(SpeedUpDto {
            processes: hcleaner_platform::tools::top_processes(8),
            startup_enabled,
            memory_used_bytes: usage.ram_used_bytes,
            memory_total_bytes: usage.ram_total_bytes,
            uptime_days: hcleaner_platform::system::uptime_secs() / 86_400,
        })
    }

    /// Opens one fixed Windows page (settings or Device Manager) chosen by code.
    pub fn open_windows_page(&self, code: &str) -> Result<()> {
        let target =
            Target::from_code(code).ok_or_else(|| ServiceError::new("unknown_item", code))?;
        self.tools.open(target).map_err(tool_err)
    }

    pub fn software_updates(&self) -> Result<Vec<AppUpdateDto>> {
        let mut v: Vec<AppUpdateDto> = self
            .tools
            .upgrades()
            .map_err(tool_err)?
            .into_iter()
            .map(|u| AppUpdateDto {
                id: u.id,
                name: u.name,
                version: u.version,
                available: u.available,
            })
            .collect();
        v.sort_by_key(|u| u.name.to_lowercase());
        Ok(v)
    }

    /// Starts `winget upgrade` for one package that is currently listed as upgradable.
    pub fn start_software_update(&self, id: &str) -> Result<()> {
        let listed = self.tools.upgrades().map_err(tool_err)?;
        if !listed.iter().any(|u| u.id == id) {
            return Err(ServiceError::new("unknown_item", id));
        }
        self.tools.start_upgrade(id).map_err(tool_err)
    }
}
