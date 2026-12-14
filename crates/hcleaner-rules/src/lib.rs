//! Cleanup rules are data, not code: each rule states where it may look, what it may
//! offer, how risky it is and what happens when its data is removed.

use hcleaner_core::{Category, RiskLevel};
use hcleaner_platform::PathResolver;
use serde::{Deserialize, Serialize};

pub use hcleaner_safety::policy::glob_match;

const WINDOWS_QUICK: &str = include_str!("../../../resources/rules/windows-quick.json");
const WINDOWS_BROWSERS: &str = include_str!("../../../resources/rules/windows-browsers.json");

/// A wildcard (`*`, `?`) in a root template may match at most this many folders.
const MAX_WILDCARD_MATCHES: usize = 64;

#[derive(Debug, thiserror::Error)]
pub enum RuleError {
    #[error("rule file is not valid JSON: {0}")]
    Parse(#[from] serde_json::Error),
    #[error("rule `{id}` is invalid: {reason}")]
    Invalid { id: String, reason: String },
}

/// How a rule turns a root folder into removable items.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Strategy {
    /// Every direct child of the root (file or folder) is one item.
    ChildEntries,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rule {
    /// Unique, stable id.
    pub id: String,
    /// English display name (the UI translates by id).
    pub name: String,
    pub category: Category,
    pub application: String,
    pub description: String,
    /// Supported operating systems: `windows`, `macos`, `linux`.
    pub os: Vec<String>,
    /// Rule applies only if at least one of these paths exists. Empty = always.
    #[serde(default)]
    pub detect_any: Vec<String>,
    /// Allowed scan roots (`%VAR%\sub\folder`). Nothing outside them is ever offered.
    pub roots: Vec<String>,
    /// If not empty, only entries whose name matches one of these globs are offered.
    #[serde(default)]
    pub include_names: Vec<String>,
    /// Entries whose name matches are never offered.
    #[serde(default)]
    pub exclude_names: Vec<String>,
    /// Executable names (such as `chrome.exe`). While one of them is running the rule offers
    /// nothing and the user is asked to close the program first.
    #[serde(default)]
    pub blocked_by_processes: Vec<String>,
    pub min_age_days: u32,
    pub risk: RiskLevel,
    pub default_selected: bool,
    /// The owning application recreates the data by itself.
    pub regenerates: bool,
    /// Translation key describing what happens when the data is removed.
    pub consequence: String,
    pub strategy: Strategy,
}

#[derive(Deserialize)]
struct RuleFile {
    schema_version: u32,
    rules: Vec<Rule>,
}

impl Rule {
    pub fn supports_os(&self, os: &str) -> bool {
        self.os.iter().any(|o| o.eq_ignore_ascii_case(os))
    }

    /// Resolved allowed roots. Templates that cannot be resolved are dropped.
    pub fn resolved_roots(&self, resolver: &PathResolver) -> Vec<std::path::PathBuf> {
        self.roots
            .iter()
            .filter_map(|t| resolver.expand(t))
            .flat_map(|p| expand_wildcards(&p))
            .collect()
    }

    /// True when the rule's detection conditions hold on this machine.
    pub fn detected(&self, resolver: &PathResolver) -> bool {
        self.detect_any.is_empty()
            || self
                .detect_any
                .iter()
                .filter_map(|t| resolver.expand(t))
                .any(|p| p.exists())
    }

    pub fn name_allowed(&self, name: &str) -> bool {
        let included =
            self.include_names.is_empty() || self.include_names.iter().any(|g| glob_match(g, name));
        included && !self.exclude_names.iter().any(|g| glob_match(g, name))
    }

    pub fn validate(&self) -> Result<(), RuleError> {
        let bad = |reason: &str| RuleError::Invalid {
            id: self.id.clone(),
            reason: reason.into(),
        };
        if self.id.trim().is_empty()
            || !self
                .id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_')
        {
            return Err(bad("id must be non-empty ASCII [A-Za-z0-9._]"));
        }
        if self.name.trim().is_empty() || self.description.trim().is_empty() {
            return Err(bad("name and description are required"));
        }
        if self.os.is_empty() {
            return Err(bad("at least one supported OS is required"));
        }
        if self.roots.is_empty() {
            return Err(bad("at least one allowed root is required"));
        }
        for t in self.roots.iter().chain(self.detect_any.iter()) {
            if !t.starts_with('%') || t.contains("..") {
                return Err(bad(
                    "paths must start with a %VARIABLE% and must not contain `..`",
                ));
            }
        }
        for pr in &self.blocked_by_processes {
            if pr.trim().is_empty() || pr.contains(['\\', '/', '*', '?']) {
                return Err(bad("blocked_by_processes must be plain executable names"));
            }
        }
        if self.min_age_days == 0 && self.blocked_by_processes.is_empty() {
            return Err(bad(
                "min_age_days may be 0 only when the rule waits for its program to be closed",
            ));
        }
        if self.risk == RiskLevel::Protected {
            return Err(bad(
                "PROTECTED rules cannot exist: protected data is never offered",
            ));
        }
        if self.default_selected && self.risk != RiskLevel::Safe {
            return Err(bad("only SAFE rules may be selected by default"));
        }
        if self.consequence.trim().is_empty() {
            return Err(bad("a consequence key is required"));
        }
        Ok(())
    }
}

pub fn parse_rules(json: &str) -> Result<Vec<Rule>, RuleError> {
    let file: RuleFile = serde_json::from_str(json)?;
    if file.schema_version != 1 {
        return Err(RuleError::Invalid {
            id: "*".into(),
            reason: format!("unsupported schema_version {}", file.schema_version),
        });
    }
    let mut seen = std::collections::HashSet::new();
    for r in &file.rules {
        r.validate()?;
        if !seen.insert(r.id.clone()) {
            return Err(RuleError::Invalid {
                id: r.id.clone(),
                reason: "duplicate id".into(),
            });
        }
    }
    Ok(file.rules)
}

/// Expands `*` and `?` in folder names of a resolved root, so one rule can cover every
/// browser profile. Only real folders match; links and junctions never do. The result is
/// still checked by the scanner exactly like a root written out by hand.
fn expand_wildcards(path: &std::path::Path) -> Vec<std::path::PathBuf> {
    use std::path::{Component, PathBuf};
    if !path.to_string_lossy().contains(['*', '?']) {
        return vec![path.to_path_buf()];
    }
    let mut candidates = vec![PathBuf::new()];
    for comp in path.components() {
        let name = comp.as_os_str().to_string_lossy().into_owned();
        let wildcard = matches!(comp, Component::Normal(_)) && name.contains(['*', '?']);
        if !wildcard {
            for c in &mut candidates {
                c.push(comp.as_os_str());
            }
            continue;
        }
        let mut next = Vec::new();
        for base in &candidates {
            let Ok(entries) = std::fs::read_dir(base) else {
                continue;
            };
            let mut names: Vec<_> = entries
                .flatten()
                .filter(|e| {
                    e.file_type()
                        .is_ok_and(|ft| ft.is_dir() && !ft.is_symlink())
                })
                .map(|e| e.file_name())
                .filter(|n| glob_match(&name, &n.to_string_lossy()))
                .collect();
            names.sort();
            for n in names {
                if next.len() >= MAX_WILDCARD_MATCHES {
                    break;
                }
                next.push(base.join(n));
            }
        }
        candidates = next;
        if candidates.is_empty() {
            break;
        }
    }
    candidates
}

/// Built-in conservative rules for Windows.
pub fn builtin_rules() -> Result<Vec<Rule>, RuleError> {
    let mut all: Vec<Rule> = Vec::new();
    for file in [WINDOWS_QUICK, WINDOWS_BROWSERS] {
        all.extend(parse_rules(file)?);
    }
    let mut seen = std::collections::HashSet::new();
    for r in &all {
        if !seen.insert(r.id.clone()) {
            return Err(RuleError::Invalid {
                id: r.id.clone(),
                reason: "duplicate id".into(),
            });
        }
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_rules_are_valid_and_conservative() {
        let rules = builtin_rules().unwrap();
        assert!(rules.len() >= 10);
        for r in &rules {
            assert!(r.supports_os("windows"));
            assert!(
                r.min_age_days >= 1 || !r.blocked_by_processes.is_empty(),
                "{} must have a minimum age",
                r.id
            );
            if r.risk != RiskLevel::Safe {
                assert!(!r.default_selected, "{}", r.id);
            }
        }
    }

    #[test]
    fn rejects_unsafe_definitions() {
        let base = &builtin_rules().unwrap()[0];
        let mut r = base.clone();
        r.roots = vec!["C:\\Windows".into()];
        assert!(r.validate().is_err());
        let mut r = base.clone();
        r.roots = vec!["%TEMP%\\..\\Windows".into()];
        assert!(r.validate().is_err());
        let mut r = base.clone();
        r.risk = RiskLevel::ReviewRequired;
        r.default_selected = true;
        assert!(r.validate().is_err());
        let mut r = base.clone();
        r.risk = RiskLevel::Protected;
        assert!(r.validate().is_err());
    }

    #[test]
    fn duplicate_ids_are_rejected() {
        let one = serde_json::to_value(&builtin_rules().unwrap()[0]).unwrap();
        let json = serde_json::json!({"schema_version":1,"rules":[one.clone(), one]}).to_string();
        assert!(parse_rules(&json).is_err());
    }

    #[test]
    fn name_filters_apply() {
        let rules = builtin_rules().unwrap();
        let thumbs = rules
            .iter()
            .find(|r| r.id == "win.thumbnail_cache")
            .unwrap();
        assert!(thumbs.name_allowed("thumbcache_256.db"));
        assert!(!thumbs.name_allowed("desktop.ini"));
    }

    #[test]
    fn browser_rules_wait_for_the_browser_and_never_touch_personal_data() {
        let rules = builtin_rules().unwrap();
        let browsers: Vec<_> = rules
            .iter()
            .filter(|r| r.category == hcleaner_core::Category::BrowserCache)
            .collect();
        assert!(browsers.len() >= 4);
        for r in browsers {
            assert!(!r.blocked_by_processes.is_empty(), "{}", r.id);
            assert_eq!(r.risk, RiskLevel::Safe, "{}", r.id);
            for root in &r.roots {
                let lower = root.to_lowercase();
                for personal in [
                    "cookies",
                    "login data",
                    "history",
                    "bookmarks",
                    "web data",
                    "extensions",
                    "local storage",
                ] {
                    assert!(!lower.contains(personal), "{} touches {personal}", r.id);
                }
                assert!(
                    lower.ends_with("\\cache")
                        || lower.ends_with("\\code cache")
                        || lower.ends_with("\\gpucache")
                        || lower.ends_with("\\cache2"),
                    "{root}"
                );
            }
        }
    }

    #[test]
    fn zero_minimum_age_requires_a_blocking_program() {
        let mut r = builtin_rules().unwrap()[0].clone();
        r.min_age_days = 0;
        assert!(r.validate().is_err());
        r.blocked_by_processes = vec!["chrome.exe".into()];
        assert!(r.validate().is_ok());
        r.blocked_by_processes = vec!["..\\chrome.exe".into()];
        assert!(r.validate().is_err());
        r.blocked_by_processes = vec!["*.exe".into()];
        assert!(r.validate().is_err());
    }

    #[test]
    fn wildcard_roots_match_real_folders_only() {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path();
        for p in ["Default", "Profile 1", "Profile 2"] {
            std::fs::create_dir_all(base.join("User Data").join(p).join("Cache")).unwrap();
        }
        std::fs::create_dir_all(base.join("User Data").join("Profile 3")).unwrap(); // no Cache
        std::fs::write(base.join("User Data").join("Local State"), b"x").unwrap(); // a file
        let resolver = PathResolver::new().with("LOCALAPPDATA", base);
        let mut r = builtin_rules().unwrap()[0].clone();
        r.roots = vec!["%LOCALAPPDATA%\\User Data\\*\\Cache".into()];
        let roots = r.resolved_roots(&resolver);
        let mut names: Vec<String> = roots
            .iter()
            .map(|p| {
                p.parent()
                    .unwrap()
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        names.sort();
        // every folder matches, plain files do not; a missing `Cache` is skipped by the scanner
        assert_eq!(names, ["Default", "Profile 1", "Profile 2", "Profile 3"]);
        // a wildcard that matches nothing yields no roots (and never the literal `*`)
        r.roots = vec!["%LOCALAPPDATA%\\Nope\\*\\Cache".into()];
        assert!(r.resolved_roots(&resolver).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn wildcards_do_not_follow_links() {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path();
        let outside = base.join("outside");
        std::fs::create_dir_all(outside.join("Cache")).unwrap();
        std::fs::create_dir_all(base.join("User Data")).unwrap();
        std::os::unix::fs::symlink(&outside, base.join("User Data").join("Linked")).unwrap();
        let resolver = PathResolver::new().with("LOCALAPPDATA", base);
        let mut r = builtin_rules().unwrap()[0].clone();
        r.roots = vec!["%LOCALAPPDATA%\\User Data\\*\\Cache".into()];
        assert!(r.resolved_roots(&resolver).is_empty());
    }
}
