use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

/// Expands `%VARIABLE%\relative\path` templates used by cleanup rules.
///
/// Variables are injected, so tests can point rules at a synthetic fixture tree and
/// never touch the real profile of the developer.
#[derive(Debug, Clone, Default)]
pub struct PathResolver {
    vars: HashMap<String, PathBuf>,
}

impl PathResolver {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with(mut self, name: &str, value: impl Into<PathBuf>) -> Self {
        self.vars.insert(name.to_ascii_uppercase(), value.into());
        self
    }

    /// Reads the well-known Windows folders from the environment (with a `HOME` fallback
    /// so the engine can also run on other platforms).
    pub fn from_env() -> Self {
        let mut r = Self::new();
        for key in [
            "TEMP",
            "TMP",
            "LOCALAPPDATA",
            "APPDATA",
            "USERPROFILE",
            "PROGRAMDATA",
            "WINDIR",
            "SYSTEMROOT",
            "PROGRAMFILES",
            "PROGRAMFILES(X86)",
            "ONEDRIVE",
            "HOMEDRIVE",
        ] {
            if let Some(v) = std::env::var_os(key).filter(|v| !v.is_empty()) {
                r.vars.insert(key.to_string(), PathBuf::from(v));
            }
        }
        if !r.vars.contains_key("USERPROFILE")
            && let Some(h) = std::env::var_os("HOME").filter(|v| !v.is_empty())
        {
            r.vars.insert("USERPROFILE".into(), PathBuf::from(h));
        }
        if !r.vars.contains_key("TEMP") {
            r.vars.insert("TEMP".into(), std::env::temp_dir());
        }
        r
    }

    pub fn var(&self, name: &str) -> Option<&Path> {
        self.vars
            .get(&name.to_ascii_uppercase())
            .map(|p| p.as_path())
    }

    /// Expands one template. Returns `None` when the variable is unknown, the template is
    /// malformed or it tries to escape upwards with `..`.
    pub fn expand(&self, template: &str) -> Option<PathBuf> {
        let template = template.trim();
        // Rules must start from a known %VARIABLE%.
        let stripped = template.strip_prefix('%')?;
        let end = stripped.find('%')?;
        let name = &stripped[..end];
        let rest = &stripped[end + 1..];
        let base = self.var(name)?.to_path_buf();
        let mut out = base;
        for seg in rest.split(['\\', '/']) {
            match seg {
                "" | "." => {}
                ".." => return None,
                s if s.contains('%') => return None,
                s => out.push(s),
            }
        }
        // A fully-resolved path must not contain parent components.
        if out.components().any(|c| matches!(c, Component::ParentDir)) {
            return None;
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_both_separators() {
        let r = PathResolver::new().with("LocalAppData", "/fix/local");
        let p = r
            .expand("%LOCALAPPDATA%\\Microsoft/Windows\\INetCache")
            .unwrap();
        assert_eq!(p, PathBuf::from("/fix/local/Microsoft/Windows/INetCache"));
    }

    #[test]
    fn rejects_traversal_unknown_and_bare_paths() {
        let r = PathResolver::new().with("TEMP", "/fix/tmp");
        assert!(r.expand("%TEMP%\\..\\Windows").is_none());
        assert!(r.expand("%NOPE%\\x").is_none());
        assert!(r.expand("C:\\Windows").is_none());
        assert!(r.expand("%TEMP%\\%TEMP%").is_none());
    }
}
