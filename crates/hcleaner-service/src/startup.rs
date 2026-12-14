//! Startup manager: lists what starts with Windows and lets the user switch per-user entries
//! on or off through the official `StartupApproved` mechanism. Nothing is deleted or edited.

use crate::dto::StartupEntryDto;
use crate::{AppService, Result, ServiceError};
use hcleaner_platform::startup::StartupEntry;

fn entry_id(e: &StartupEntry) -> String {
    format!("{}:{}", e.source.code(), e.name)
}

fn to_dto(e: &StartupEntry) -> StartupEntryDto {
    StartupEntryDto {
        id: entry_id(e),
        source: e.source.code().into(),
        name: e.name.clone(),
        command: e.command.clone(),
        enabled: e.enabled,
        can_toggle: e.source.can_toggle(),
    }
}

impl AppService {
    pub fn startup_entries(&self) -> Result<Vec<StartupEntryDto>> {
        let mut v: Vec<StartupEntryDto> = self
            .startup
            .list()
            .map_err(|m| ServiceError::new("io", m))?
            .iter()
            .map(to_dto)
            .collect();
        v.sort_by_key(|e| e.name.to_lowercase());
        Ok(v)
    }

    /// Enables or disables one per-user startup entry, then returns the refreshed list.
    pub fn set_startup_enabled(&self, id: &str, enabled: bool) -> Result<Vec<StartupEntryDto>> {
        let entries = self
            .startup
            .list()
            .map_err(|m| ServiceError::new("io", m))?;
        let entry = entries
            .iter()
            .find(|e| entry_id(e) == id)
            .ok_or_else(|| ServiceError::new("unknown_item", id))?;
        if !entry.source.can_toggle() {
            return Err(ServiceError::new(
                "startup_read_only",
                "this entry needs administrator rights",
            ));
        }
        if entry.enabled != enabled {
            self.startup
                .set_enabled(entry.source, &entry.name, enabled)
                .map_err(|m| ServiceError::new("io", m))?;
        }
        self.startup_entries()
    }
}
