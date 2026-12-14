use crate::pathutil::PathCmp;
use crate::reject::RejectReason;
use hcleaner_platform::PathResolver;
use std::path::{Path, PathBuf};

/// Directory or file names that are never removed, wherever they appear.
const PROTECTED_DIR_NAMES: &[&str] = &[".ssh", ".gnupg", ".git", ".svn", ".hg"];
const PROTECTED_FILE_GLOBS: &[&str] = &[
    ".env",
    ".env.*",
    "*.pem",
    "*.key",
    "*.pfx",
    "*.p12",
    "*.kdbx",
    "id_rsa*",
    "id_ed25519*",
    "*.sqlite",
    "*.sql",
    "*.bak",
];

/// Protected locations plus name-based protections for secrets and repositories.
#[derive(Debug, Clone)]
pub struct SafetyPolicy {
    cmp: PathCmp,
    protected_roots: Vec<PathBuf>,
}

impl SafetyPolicy {
    pub fn new(cmp: PathCmp, protected_roots: Vec<PathBuf>) -> Self {
        Self {
            cmp,
            protected_roots,
        }
    }

    /// Default policy for Windows: system, program and personal-data folders.
    pub fn for_windows(resolver: &PathResolver) -> Self {
        let mut roots: Vec<PathBuf> = Vec::new();
        for var in [
            "WINDIR",
            "SYSTEMROOT",
            "PROGRAMFILES",
            "PROGRAMFILES(X86)",
            "ONEDRIVE",
        ] {
            if let Some(p) = resolver.var(var) {
                roots.push(p.to_path_buf());
            }
        }
        if let Some(profile) = resolver.var("USERPROFILE") {
            for sub in [
                "Documents",
                "Desktop",
                "Pictures",
                "Videos",
                "Music",
                "Downloads",
                "OneDrive",
                ".ssh",
                ".gnupg",
                "Contacts",
                "Favorites",
            ] {
                roots.push(profile.join(sub));
            }
        }
        for (var, subs) in [
            (
                "APPDATA",
                &[
                    "Microsoft\\Credentials",
                    "Microsoft\\Protect",
                    "Microsoft\\Vault",
                    "Microsoft\\SystemCertificates",
                ][..],
            ),
            (
                "LOCALAPPDATA",
                &["Microsoft\\Credentials", "Microsoft\\Vault"][..],
            ),
        ] {
            if let Some(base) = resolver.var(var) {
                for s in subs {
                    roots.push(
                        s.split('\\')
                            .fold(base.to_path_buf(), |acc, seg| acc.join(seg)),
                    );
                }
            }
        }
        Self::new(PathCmp::native(), roots)
    }

    /// Policy for the Duplicate Finder. Unlike [`Self::for_windows`] it does NOT protect the
    /// personal folders (Documents, Pictures, ...): finding copies there is the whole point,
    /// and the user chooses the folders, picks the copies and confirms. System, program,
    /// credential and application-data locations stay protected, and the name/extension
    /// protections (`.git`, `.env`, keys, databases, backups) still apply.
    pub fn for_duplicates(resolver: &PathResolver) -> Self {
        let mut roots: Vec<PathBuf> = Vec::new();
        for var in [
            "WINDIR",
            "SYSTEMROOT",
            "PROGRAMFILES",
            "PROGRAMFILES(X86)",
            "PROGRAMDATA",
            "APPDATA",
            "LOCALAPPDATA",
        ] {
            if let Some(p) = resolver.var(var) {
                roots.push(p.to_path_buf());
            }
        }
        if let Some(profile) = resolver.var("USERPROFILE") {
            for sub in [".ssh", ".gnupg"] {
                roots.push(profile.join(sub));
            }
        }
        Self::new(PathCmp::native(), roots)
    }

    pub fn cmp(&self) -> PathCmp {
        self.cmp
    }

    /// Cheap name-only test used while walking a subtree.
    pub fn name_is_protected(&self, name: &str, is_dir: bool) -> bool {
        let lower = name.to_ascii_lowercase();
        if is_dir && PROTECTED_DIR_NAMES.contains(&lower.as_str()) {
            return true;
        }
        if !is_dir || lower.starts_with(".env") {
            return PROTECTED_FILE_GLOBS.iter().any(|g| glob_match(g, &lower));
        }
        false
    }

    /// Full test for a removal target.
    pub fn check(&self, path: &Path) -> Result<(), RejectReason> {
        // Drive roots and filesystem roots can never be targets.
        if path.parent().is_none() {
            return Err(RejectReason::Protected);
        }
        for root in &self.protected_roots {
            // Inside a protected folder, or an ancestor of one (e.g. C:\Users).
            if self.cmp.starts_with(path, root) || self.cmp.starts_with(root, path) {
                return Err(RejectReason::Protected);
            }
        }
        let comps: Vec<_> = path.components().collect();
        for (i, c) in comps.iter().enumerate() {
            let name = c.as_os_str().to_string_lossy();
            let last = i + 1 == comps.len();
            // Intermediate components are directories; the last one may be a file.
            let is_dir = !last;
            if self.name_is_protected(&name, is_dir) {
                return Err(RejectReason::Protected);
            }
        }
        Ok(())
    }
}

/// User-defined persistent exclusions (files or folders).
#[derive(Debug, Clone)]
pub struct ExclusionSet {
    cmp: PathCmp,
    paths: Vec<PathBuf>,
}

impl ExclusionSet {
    pub fn new(cmp: PathCmp) -> Self {
        Self {
            cmp,
            paths: Vec::new(),
        }
    }
    pub fn native() -> Self {
        Self::new(PathCmp::native())
    }
    pub fn add(&mut self, p: PathBuf) {
        if !self.paths.iter().any(|e| self.cmp.same(e, &p)) {
            self.paths.push(p);
        }
    }
    pub fn remove(&mut self, p: &Path) {
        let cmp = self.cmp;
        self.paths.retain(|e| !cmp.same(e, p));
    }
    pub fn paths(&self) -> &[PathBuf] {
        &self.paths
    }
    /// `path` is an excluded entry or lives inside an excluded folder.
    pub fn is_excluded(&self, path: &Path) -> bool {
        self.paths.iter().any(|e| self.cmp.starts_with(path, e))
    }
    /// Something inside `dir` is excluded, so `dir` as a whole must not be removed.
    pub fn has_excluded_inside(&self, dir: &Path) -> bool {
        self.paths.iter().any(|e| self.cmp.strictly_within(e, dir))
    }
    pub fn covers(&self, path: &Path) -> bool {
        self.is_excluded(path) || self.has_excluded_inside(path)
    }
}

/// Minimal case-insensitive glob supporting `*` and `?` (inputs are expected lower-case).
pub fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let (mut pi, mut ti, mut star, mut mark) = (0usize, 0usize, None::<usize>, 0usize);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ti;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy() -> SafetyPolicy {
        let r = PathResolver::new()
            .with("WINDIR", "/win")
            .with("USERPROFILE", "/home/u")
            .with("LOCALAPPDATA", "/home/u/AppData/Local");
        let mut p = SafetyPolicy::for_windows(&r);
        p.cmp = PathCmp::new(false);
        p
    }

    #[test]
    fn glob_basics() {
        assert!(glob_match("thumbcache_*.db", "thumbcache_256.db"));
        assert!(!glob_match("thumbcache_*.db", "thumbcache_256.dat"));
        assert!(glob_match("*.DMP", "crash.dmp"));
        assert!(glob_match("a?c", "abc"));
    }

    #[test]
    fn protected_roots_children_and_ancestors() {
        let p = policy();
        assert_eq!(
            p.check(Path::new("/win/System32/x")),
            Err(RejectReason::Protected)
        );
        assert_eq!(
            p.check(Path::new("/home/u/Documents/a.txt")),
            Err(RejectReason::Protected)
        );
        // ancestor of a protected folder
        assert_eq!(p.check(Path::new("/home/u")), Err(RejectReason::Protected));
        // filesystem root
        assert_eq!(p.check(Path::new("/")), Err(RejectReason::Protected));
        // legitimate cache location
        assert!(p.check(Path::new("/home/u/AppData/Local/Temp/abc")).is_ok());
    }

    #[test]
    fn secrets_and_repos_are_protected_by_name() {
        let p = policy();
        for bad in [
            "/home/u/AppData/Local/Temp/proj/.git/config",
            "/home/u/AppData/Local/Temp/.env",
            "/home/u/AppData/Local/Temp/.env.production",
            "/home/u/AppData/Local/Temp/server.pem",
            "/home/u/AppData/Local/Temp/id_rsa",
            "/home/u/AppData/Local/Temp/db.sqlite",
        ] {
            assert_eq!(
                p.check(Path::new(bad)),
                Err(RejectReason::Protected),
                "{bad}"
            );
        }
        assert!(
            p.check(Path::new("/home/u/AppData/Local/Temp/report.tmp"))
                .is_ok()
        );
    }

    #[test]
    fn exclusions_cover_both_directions() {
        let mut ex = ExclusionSet::new(PathCmp::new(false));
        ex.add(PathBuf::from("/t/keep/file.txt"));
        ex.add(PathBuf::from("/t/keepdir"));
        assert!(ex.is_excluded(Path::new("/t/keepdir/sub/x")));
        assert!(ex.has_excluded_inside(Path::new("/t/keep")));
        assert!(ex.covers(Path::new("/t/keep")));
        assert!(!ex.covers(Path::new("/t/other")));
        ex.remove(Path::new("/t/keepdir"));
        assert!(!ex.covers(Path::new("/t/keepdir/sub")));
    }
}
