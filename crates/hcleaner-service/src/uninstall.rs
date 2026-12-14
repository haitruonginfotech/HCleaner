//! Uninstaller: lists installed programs and starts a program's own uninstaller.
//! HCleaner removes nothing itself and never runs a "quiet" uninstall behind the user's back.

use crate::dto::InstalledAppDto;
use crate::{AppService, Result, ServiceError};
use hcleaner_platform::uninstall::InstalledApp;

fn app_id(a: &InstalledApp) -> String {
    format!("{}:{}", a.scope.code(), a.key)
}

impl AppService {
    pub fn installed_apps(&self) -> Result<Vec<InstalledAppDto>> {
        let mut v: Vec<InstalledAppDto> = self
            .apps
            .list()
            .map_err(|m| ServiceError::new("io", m))?
            .iter()
            .map(|a| InstalledAppDto {
                id: app_id(a),
                name: a.name.clone(),
                version: a.version.clone(),
                publisher: a.publisher.clone(),
                install_date: a.install_date.clone(),
                size_bytes: a.size_kb * 1024,
                scope: a.scope.code().into(),
            })
            .collect();
        v.sort_by_key(|a| a.name.to_lowercase());
        Ok(v)
    }

    /// Starts the uninstaller of one listed program (the user confirmed in the UI).
    pub fn start_uninstall(&self, id: &str) -> Result<()> {
        let apps = self.apps.list().map_err(|m| ServiceError::new("io", m))?;
        let app = apps
            .iter()
            .find(|a| app_id(a) == id)
            .ok_or_else(|| ServiceError::new("unknown_item", id))?;
        self.apps
            .launch_uninstaller(app)
            .map_err(|m| ServiceError::new("io", m))
    }
}
