use std::io;
use std::path::{Component, Path, PathBuf};

/// Path comparison that is case-insensitive on Windows and case-sensitive elsewhere.
#[derive(Debug, Clone, Copy)]
pub struct PathCmp {
    case_insensitive: bool,
}

impl PathCmp {
    pub fn native() -> Self {
        Self {
            case_insensitive: cfg!(windows),
        }
    }
    pub fn new(case_insensitive: bool) -> Self {
        Self { case_insensitive }
    }

    fn key(&self, p: &Path) -> Vec<String> {
        p.components()
            .filter(|c| !matches!(c, Component::CurDir))
            .map(|c| {
                let s = c.as_os_str().to_string_lossy().into_owned();
                if self.case_insensitive {
                    s.to_lowercase()
                } else {
                    s
                }
            })
            .collect()
    }

    pub fn same(&self, a: &Path, b: &Path) -> bool {
        self.key(a) == self.key(b)
    }

    /// `path` equals `base` or lies inside it.
    pub fn starts_with(&self, path: &Path, base: &Path) -> bool {
        let (p, b) = (self.key(path), self.key(base));
        p.len() >= b.len() && p[..b.len()] == b[..]
    }

    /// `path` lies strictly inside `base` (not equal).
    pub fn strictly_within(&self, path: &Path, base: &Path) -> bool {
        let (p, b) = (self.key(path), self.key(base));
        p.len() > b.len() && p[..b.len()] == b[..]
    }
}

/// Removes the Windows verbatim prefix (`\\?\C:\x` -> `C:\x`, `\\?\UNC\s\x` -> `\\s\x`).
pub fn strip_verbatim_str(s: &str) -> Option<String> {
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        return Some(format!(r"\\{rest}"));
    }
    if let Some(rest) = s.strip_prefix(r"\\?\") {
        // Only plain drive paths are safe to simplify.
        let b = rest.as_bytes();
        if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
            return Some(rest.to_string());
        }
    }
    None
}

/// Canonical path (symlinks and junctions resolved) without the `\\?\` noise.
pub fn canonical(p: &Path) -> io::Result<PathBuf> {
    let c = std::fs::canonicalize(p)?;
    if cfg!(windows)
        && let Some(s) = c.to_str().and_then(strip_verbatim_str)
    {
        return Ok(PathBuf::from(s));
    }
    Ok(c)
}

/// Validates a path that arrives from outside the engine: it must be absolute and contain
/// no `.` or `..` components. Nothing is touched on disk.
pub fn lexical_absolute(p: &Path) -> Result<PathBuf, &'static str> {
    if !p.is_absolute() {
        return Err("path_not_absolute");
    }
    if p.components()
        .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
    {
        return Err("path_traversal");
    }
    Ok(p.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_sensitivity_follows_setting() {
        let ci = PathCmp::new(true);
        let cs = PathCmp::new(false);
        assert!(ci.same(Path::new("/A/b"), Path::new("/a/B")));
        assert!(!cs.same(Path::new("/A/b"), Path::new("/a/B")));
    }

    #[test]
    fn within_semantics() {
        let c = PathCmp::new(false);
        assert!(c.starts_with(Path::new("/a/b"), Path::new("/a/b")));
        assert!(!c.strictly_within(Path::new("/a/b"), Path::new("/a/b")));
        assert!(c.strictly_within(Path::new("/a/b/c"), Path::new("/a/b")));
        assert!(!c.strictly_within(Path::new("/a/bc"), Path::new("/a/b")));
    }

    #[test]
    fn verbatim_prefix_stripping() {
        assert_eq!(
            strip_verbatim_str(r"\\?\C:\Users\x").as_deref(),
            Some(r"C:\Users\x")
        );
        assert_eq!(
            strip_verbatim_str(r"\\?\UNC\srv\share\f").as_deref(),
            Some(r"\\srv\share\f")
        );
        assert_eq!(strip_verbatim_str(r"C:\Users"), None);
    }

    #[test]
    fn lexical_validation_rejects_traversal_and_relative() {
        // `/a/b` is not absolute on Windows (no drive letter), so use a native absolute path.
        let (abs, abs_dots) = if cfg!(windows) {
            (r"C:\a\b", r"C:\a\..\b")
        } else {
            ("/a/b", "/a/../b")
        };
        assert!(lexical_absolute(Path::new(abs_dots)).is_err());
        assert!(lexical_absolute(Path::new("a/b")).is_err());
        assert!(lexical_absolute(Path::new(abs)).is_ok());
    }
}
