use serde::{Deserialize, Serialize};

/// User preferences. Every field has a safe default; unknown or corrupt stored data
/// falls back to the defaults instead of failing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// `system`, `en` or `vi`.
    pub language: String,
    /// `system`, `light` or `dark`.
    pub theme: String,
    /// `eco`, `balanced` or `performance`.
    pub performance_profile: String,
    /// Global minimum file age in days (0 = use each rule's own value).
    pub min_file_age_days: u32,
    /// Global minimum item size in bytes.
    pub min_file_size_bytes: u64,
    /// Preselect a dry run in the cleanup dialog.
    pub dry_run_by_default: bool,
    /// Days to keep cleanup history (0 = forever).
    pub history_retention_days: u32,
    /// Ask GitHub for a newer release when the app starts (off by default).
    pub check_updates_on_start: bool,
    pub sidebar_collapsed: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: "system".into(),
            theme: "system".into(),
            performance_profile: "balanced".into(),
            min_file_age_days: 0,
            min_file_size_bytes: 0,
            dry_run_by_default: false,
            history_retention_days: 90,
            check_updates_on_start: false,
            sidebar_collapsed: false,
        }
    }
}

impl Settings {
    pub fn validate(&self) -> Result<(), String> {
        let one_of = |v: &str, allowed: &[&str], name: &str| {
            if allowed.contains(&v) {
                Ok(())
            } else {
                Err(format!("invalid {name}: {v}"))
            }
        };
        one_of(&self.language, &["system", "en", "vi"], "language")?;
        one_of(&self.theme, &["system", "light", "dark"], "theme")?;
        one_of(
            &self.performance_profile,
            &["eco", "balanced", "performance"],
            "performance profile",
        )?;
        if self.min_file_age_days > 3650 {
            return Err("minimum file age is limited to 3650 days".into());
        }
        if self.history_retention_days > 3650 {
            return Err("history retention is limited to 3650 days".into());
        }
        Ok(())
    }

    /// Worker threads for the chosen profile on a machine with `cores` logical cores.
    pub fn workers(&self, cores: usize) -> usize {
        let cores = cores.max(1);
        match self.performance_profile.as_str() {
            "eco" => 1,
            "performance" => cores.min(16),
            _ => (cores / 2).clamp(2, 4),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid_and_private() {
        let s = Settings::default();
        assert!(s.validate().is_ok());
        assert!(
            !s.check_updates_on_start,
            "no network activity unless the user opts in"
        );
    }

    #[test]
    fn validation_rejects_unknown_values() {
        let s = Settings {
            theme: "neon".into(),
            ..Settings::default()
        };
        assert!(s.validate().is_err());
        let s = Settings {
            min_file_age_days: 99_999,
            ..Settings::default()
        };
        assert!(s.validate().is_err());
    }

    #[test]
    fn worker_counts_follow_profiles() {
        let mut s = Settings::default();
        assert_eq!(s.workers(12), 4);
        assert_eq!(s.workers(2), 2);
        s.performance_profile = "eco".into();
        assert_eq!(s.workers(12), 1);
        s.performance_profile = "performance".into();
        assert_eq!(s.workers(12), 12);
        assert_eq!(s.workers(64), 16);
    }

    #[test]
    fn partial_json_fills_defaults() {
        let s: Settings = serde_json::from_str(r#"{"theme":"dark"}"#).unwrap();
        assert_eq!(s.theme, "dark");
        assert_eq!(s.language, "system");
    }
}
