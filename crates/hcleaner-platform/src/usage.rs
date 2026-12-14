//! How often programs are started, read from the per-user "UserAssist" registry data that
//! Windows keeps for programs launched from Explorer or the Start menu. It is a best-effort
//! signal: programs started in other ways (command line, services, shortcuts that are not
//! resolved) have no entry, and the figure then stays "unknown" instead of being guessed.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageEntry {
    /// Lower-case path with `\` separators and known-folder GUIDs expanded.
    pub path: String,
    pub run_count: u32,
    pub last_run_unix: Option<u64>,
}

pub trait UsageBackend: Send + Sync {
    fn entries(&self) -> Vec<UsageEntry>;
}

/// ROT13, the (only) obfuscation Windows applies to UserAssist value names.
pub fn rot13(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'a'..='z' => (((c as u8 - b'a') + 13) % 26 + b'a') as char,
            'A'..='Z' => (((c as u8 - b'A') + 13) % 26 + b'A') as char,
            _ => c,
        })
        .collect()
}

/// Seconds since 1970 for a Windows FILETIME (100 ns ticks since 1601); `None` for 0 / invalid.
pub fn filetime_to_unix(ft: u64) -> Option<u64> {
    if ft == 0 {
        return None;
    }
    (ft / 10_000_000).checked_sub(11_644_473_600)
}

/// Run count and last run time from a UserAssist value (the 72-byte layout of Windows 7+).
pub fn parse_userassist_value(data: &[u8]) -> Option<(u32, Option<u64>)> {
    if data.len() < 68 {
        return None;
    }
    let count = u32::from_le_bytes(data[4..8].try_into().ok()?);
    let ft = u64::from_le_bytes(data[60..68].try_into().ok()?);
    Some((count, filetime_to_unix(ft)))
}

const KNOWN_FOLDERS: &[(&str, &str)] = &[
    ("{6D809377-6AF0-444B-8957-A3773F02200E}", "PROGRAMFILES"),
    (
        "{7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8E}",
        "PROGRAMFILES(X86)",
    ),
    ("{F1B32785-6FBA-4FCF-9D55-7B8E7F157091}", "LOCALAPPDATA"),
    ("{3EB685DB-65F9-4CF6-A03A-E3EF65729F3D}", "APPDATA"),
    ("{5E6C858F-0E22-4760-9AFE-EA3317B67173}", "USERPROFILE"),
    ("{F38BF404-1D43-42F2-9305-67DE0B28FC23}", "WINDIR"),
];

/// Replaces a leading known-folder GUID with the real folder, then lower-cases the path.
pub fn normalize_path(path: &str, env: &dyn Fn(&str) -> Option<String>) -> String {
    let mut p = path.replace('/', "\\");
    for (guid, var) in KNOWN_FOLDERS {
        if let Some(rest) = p.strip_prefix(guid)
            && let Some(dir) = env(var)
        {
            p = format!("{}{}", dir.trim_end_matches('\\'), rest);
            break;
        }
    }
    p.to_lowercase()
}

/// Total starts and latest start of every entry under `location`; `None` when nothing matches.
pub fn usage_for(entries: &[UsageEntry], location: &str) -> Option<(u32, Option<u64>)> {
    let base = location.replace('/', "\\").to_lowercase();
    let base = base.trim_end_matches('\\');
    if base.len() < 4 {
        return None;
    }
    let prefix = format!("{base}\\");
    let mut found = false;
    let mut count = 0u32;
    let mut last: Option<u64> = None;
    for e in entries.iter().filter(|e| e.path.starts_with(&prefix)) {
        found = true;
        count = count.saturating_add(e.run_count);
        last = last.max(e.last_run_unix);
    }
    found.then_some((count, last))
}

#[cfg(not(windows))]
#[derive(Debug, Default)]
pub struct SystemUsage;

#[cfg(not(windows))]
impl UsageBackend for SystemUsage {
    fn entries(&self) -> Vec<UsageEntry> {
        Vec::new()
    }
}

#[cfg(windows)]
pub use win::SystemUsage;

#[cfg(windows)]
mod win {
    use super::*;
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ};

    const USERASSIST: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\UserAssist";

    #[derive(Debug, Default)]
    pub struct SystemUsage;

    impl UsageBackend for SystemUsage {
        fn entries(&self) -> Vec<UsageEntry> {
            let mut out = Vec::new();
            let Ok(root) =
                RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(USERASSIST, KEY_READ)
            else {
                return out;
            };
            let env = |v: &str| std::env::var(v).ok();
            for guid in root.enum_keys().flatten() {
                let Ok(count_key) = root.open_subkey_with_flags(format!(r"{guid}\Count"), KEY_READ)
                else {
                    continue;
                };
                for (name, value) in count_key.enum_values().flatten() {
                    let decoded = rot13(&name);
                    if decoded.starts_with("UEME_") {
                        continue;
                    }
                    if let Some((run_count, last_run_unix)) = parse_userassist_value(&value.bytes) {
                        out.push(UsageEntry {
                            path: normalize_path(&decoded, &env),
                            run_count,
                            last_run_unix,
                        });
                    }
                }
            }
            out
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rot13_round_trips() {
        assert_eq!(rot13("P:\\Cebtenz Svyrf"), "C:\\Program Files");
        assert_eq!(rot13(&rot13("Abc xyz 123")), "Abc xyz 123");
    }

    #[test]
    fn filetime_is_converted_to_unix_seconds() {
        // 2020-01-01T00:00:00Z
        assert_eq!(
            filetime_to_unix(132_223_104_000_000_000),
            Some(1_577_836_800)
        );
        assert_eq!(filetime_to_unix(0), None);
    }

    #[test]
    fn userassist_value_is_parsed() {
        let mut d = vec![0u8; 72];
        d[4..8].copy_from_slice(&7u32.to_le_bytes());
        d[60..68].copy_from_slice(&132_223_104_000_000_000u64.to_le_bytes());
        assert_eq!(parse_userassist_value(&d), Some((7, Some(1_577_836_800))));
        assert_eq!(parse_userassist_value(&d[..10]), None);
    }

    #[test]
    fn known_folders_are_expanded() {
        let env = |v: &str| (v == "PROGRAMFILES").then(|| r"C:\Program Files".to_string());
        assert_eq!(
            normalize_path(r"{6D809377-6AF0-444B-8957-A3773F02200E}\Foo\Foo.exe", &env),
            r"c:\program files\foo\foo.exe"
        );
        assert_eq!(normalize_path(r"D:\Apps\X.exe", &env), r"d:\apps\x.exe");
    }

    #[test]
    fn usage_is_summed_for_files_under_the_install_folder_only() {
        let e = |p: &str, c, l| UsageEntry {
            path: p.into(),
            run_count: c,
            last_run_unix: l,
        };
        let entries = vec![
            e(r"c:\program files\foo\foo.exe", 3, Some(100)),
            e(r"c:\program files\foo\tool.exe", 2, Some(200)),
            e(r"c:\program files\foobar\x.exe", 9, Some(900)),
        ];
        assert_eq!(
            usage_for(&entries, r"C:\Program Files\Foo\"),
            Some((5, Some(200)))
        );
        assert_eq!(usage_for(&entries, r"C:\Program Files\Other"), None);
        assert_eq!(usage_for(&entries, "C:"), None);
    }
}
