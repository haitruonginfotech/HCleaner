//! Installed programs, read from the Windows "Uninstall" registry keys (the same list as
//! Settings > Apps). HCleaner never removes a program itself: it only starts the program's own
//! uninstaller, exactly as Windows does, and the uninstaller asks for any permission it needs.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AppScope {
    Machine,
    Machine32,
    User,
}

impl AppScope {
    pub fn code(&self) -> &'static str {
        match self {
            AppScope::Machine => "machine",
            AppScope::Machine32 => "machine32",
            AppScope::User => "user",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledApp {
    pub scope: AppScope,
    /// Registry sub-key name (unique per scope).
    pub key: String,
    pub name: String,
    pub version: String,
    pub publisher: String,
    /// `YYYYMMDD` when the program reports it.
    pub install_date: String,
    pub size_kb: u64,
    pub uninstall_command: String,
    /// Folder the program is installed in, when the registry says so (used to measure size and
    /// to find how often it is started). Empty when unknown.
    pub install_location: String,
    /// Raw `DisplayIcon` value; parsed and validated by `icons::parse_icon_ref` before use.
    pub icon: String,
}

/// Raw values of one Uninstall key, before filtering.
#[derive(Debug, Clone, Default)]
pub struct RawEntry {
    pub display_name: Option<String>,
    pub uninstall_string: Option<String>,
    pub system_component: bool,
    pub parent_key_name: Option<String>,
    pub release_type: Option<String>,
}

/// Whether an entry belongs in the list: it needs a name and an uninstaller, and system
/// components, patches and updates are hidden like Settings does.
pub fn is_listable(e: &RawEntry) -> bool {
    let named = e
        .display_name
        .as_deref()
        .is_some_and(|n| !n.trim().is_empty());
    let has_cmd = e.uninstall_string.as_deref().is_some_and(command_is_sane);
    let is_update = e.parent_key_name.is_some()
        || e.release_type.as_deref().is_some_and(|r| {
            matches!(
                r.to_ascii_lowercase().as_str(),
                "update" | "hotfix" | "security update" | "service pack"
            )
        });
    named && has_cmd && !e.system_component && !is_update
}

/// A command line must be a single non-empty line without control characters.
pub fn command_is_sane(c: &str) -> bool {
    let t = c.trim();
    !t.is_empty() && t.len() <= 2048 && !t.chars().any(|ch| ch.is_control())
}

/// Folder of a program taken from its `DisplayIcon` value (`"C:\\App\\app.exe",0`), if it is a
/// normal program folder. Windows folders are rejected.
pub fn location_from_icon(icon: &str) -> Option<String> {
    let first = icon.split(',').next()?.trim().trim_matches('"');
    let (dir, _file) = first.rsplit_once('\\')?;
    let lower = dir.to_lowercase();
    let depth = dir.split('\\').filter(|s| !s.is_empty()).count();
    if depth < 2 || lower.contains("\\windows") || lower.ends_with("\\system32") {
        return None;
    }
    Some(dir.to_string())
}

/// A folder is only measured when it is clearly a program folder, never a drive or a system root.
pub fn location_is_measurable(path: &str) -> bool {
    let p = path.trim().trim_end_matches(['\\', '/']);
    let parts: Vec<&str> = p.split(['\\', '/']).filter(|s| !s.is_empty()).collect();
    if parts.len() < 3 || !(p.contains(':') || p.starts_with('/')) {
        return false;
    }
    let last = parts[parts.len() - 1].to_lowercase();
    !matches!(
        last.as_str(),
        "windows"
            | "system32"
            | "users"
            | "program files"
            | "program files (x86)"
            | "programdata"
            | "appdata"
            | "local"
            | "roaming"
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Measured {
    pub bytes: u64,
    /// False when the walk stopped early (limit or time), so `bytes` is a lower bound.
    pub complete: bool,
}

/// Size of a folder, read-only. Links are not followed; the walk is bounded.
pub fn measure_dir(
    root: &std::path::Path,
    max_entries: usize,
    max_time: std::time::Duration,
) -> Measured {
    let start = std::time::Instant::now();
    let mut stack = vec![root.to_path_buf()];
    let (mut bytes, mut seen) = (0u64, 0usize);
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.flatten() {
            seen += 1;
            if seen > max_entries || start.elapsed() > max_time {
                return Measured {
                    bytes,
                    complete: false,
                };
            }
            let Ok(md) = std::fs::symlink_metadata(entry.path()) else {
                continue;
            };
            if md.file_type().is_symlink() {
                continue;
            }
            if md.is_dir() {
                stack.push(entry.path());
            } else {
                bytes += md.len();
            }
        }
    }
    Measured {
        bytes,
        complete: true,
    }
}

/// `YYYYMMDD` for a Unix time (UTC).
pub fn date_from_unix(secs: u64) -> String {
    let z = (secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}{m:02}{d:02}")
}

/// Creation date of a folder, used as an estimate when the program does not report one.
pub fn folder_created_date(path: &std::path::Path) -> Option<String> {
    let t = std::fs::metadata(path).ok()?.created().ok()?;
    let secs = t.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    Some(date_from_unix(secs))
}

pub trait InstalledAppsBackend: Send + Sync {
    fn list(&self) -> Result<Vec<InstalledApp>, String>;
    /// Starts the program's own uninstaller and returns without waiting for it.
    fn launch_uninstaller(&self, app: &InstalledApp) -> Result<(), String>;
}

#[cfg(not(windows))]
#[derive(Debug, Default)]
pub struct SystemApps;

#[cfg(not(windows))]
impl InstalledAppsBackend for SystemApps {
    fn list(&self) -> Result<Vec<InstalledApp>, String> {
        Ok(Vec::new())
    }
    fn launch_uninstaller(&self, _: &InstalledApp) -> Result<(), String> {
        Err("installed programs are only available on Windows".into())
    }
}

#[cfg(windows)]
pub use win::SystemApps;

#[cfg(windows)]
mod win {
    use super::*;
    use std::os::windows::process::CommandExt;
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ};

    const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
    const UNINSTALL32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall";

    #[derive(Debug, Default)]
    pub struct SystemApps;

    fn s(key: &RegKey, name: &str) -> Option<String> {
        key.get_value::<String, _>(name).ok()
    }

    fn read_scope(hive: isize, path: &str, scope: AppScope, out: &mut Vec<InstalledApp>) {
        let Ok(root) = RegKey::predef(hive).open_subkey_with_flags(path, KEY_READ) else {
            return;
        };
        for sub in root.enum_keys().flatten() {
            let Ok(k) = root.open_subkey_with_flags(&sub, KEY_READ) else {
                continue;
            };
            let raw = RawEntry {
                display_name: s(&k, "DisplayName"),
                uninstall_string: s(&k, "UninstallString"),
                system_component: k.get_value::<u32, _>("SystemComponent").unwrap_or(0) == 1,
                parent_key_name: s(&k, "ParentKeyName"),
                release_type: s(&k, "ReleaseType"),
            };
            if !is_listable(&raw) {
                continue;
            }
            out.push(InstalledApp {
                scope,
                key: sub,
                name: raw.display_name.unwrap_or_default().trim().to_string(),
                version: s(&k, "DisplayVersion").unwrap_or_default(),
                publisher: s(&k, "Publisher").unwrap_or_default(),
                install_date: s(&k, "InstallDate").unwrap_or_default(),
                size_kb: u64::from(k.get_value::<u32, _>("EstimatedSize").unwrap_or(0)),
                uninstall_command: raw.uninstall_string.unwrap_or_default(),
                icon: s(&k, "DisplayIcon").unwrap_or_default(),
                install_location: s(&k, "InstallLocation")
                    .map(|l| {
                        l.trim()
                            .trim_matches('"')
                            .trim_end_matches('\\')
                            .to_string()
                    })
                    .filter(|l| !l.is_empty())
                    .or_else(|| s(&k, "DisplayIcon").and_then(|i| location_from_icon(&i)))
                    .unwrap_or_default(),
            });
        }
    }

    impl InstalledAppsBackend for SystemApps {
        fn list(&self) -> Result<Vec<InstalledApp>, String> {
            let mut out = Vec::new();
            read_scope(HKEY_LOCAL_MACHINE, UNINSTALL, AppScope::Machine, &mut out);
            read_scope(
                HKEY_LOCAL_MACHINE,
                UNINSTALL32,
                AppScope::Machine32,
                &mut out,
            );
            read_scope(HKEY_CURRENT_USER, UNINSTALL, AppScope::User, &mut out);
            Ok(out)
        }

        fn launch_uninstaller(&self, app: &InstalledApp) -> Result<(), String> {
            if !command_is_sane(&app.uninstall_command) {
                return Err("the uninstall command is not valid".into());
            }
            // `cmd /S /C "<command>"` runs the registered command line exactly as Windows does.
            std::process::Command::new("cmd")
                .raw_arg(format!("/S /C \"{}\"", app.uninstall_command.trim()))
                .spawn()
                .map(|_| ())
                .map_err(|e| e.to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(name: &str, cmd: &str) -> RawEntry {
        RawEntry {
            display_name: Some(name.into()),
            uninstall_string: Some(cmd.into()),
            ..Default::default()
        }
    }

    #[test]
    fn ordinary_programs_are_listed() {
        assert!(is_listable(&raw(
            "7-Zip",
            r#""C:\Program Files\7-Zip\Uninstall.exe""#
        )));
    }

    #[test]
    fn hidden_and_incomplete_entries_are_not() {
        assert!(!is_listable(&raw("", "x.exe")));
        assert!(!is_listable(&raw("   ", "x.exe")));
        assert!(!is_listable(&RawEntry {
            display_name: Some("A".into()),
            ..Default::default()
        }));
        let mut sys = raw("Runtime", "x.exe");
        sys.system_component = true;
        assert!(!is_listable(&sys));
        let mut upd = raw("KB123", "x.exe");
        upd.parent_key_name = Some("Windows".into());
        assert!(!is_listable(&upd));
        let mut hot = raw("Fix", "x.exe");
        hot.release_type = Some("Hotfix".into());
        assert!(!is_listable(&hot));
    }

    #[test]
    fn locations_come_from_icons_but_never_from_windows_folders() {
        assert_eq!(
            location_from_icon(r#""C:\Program Files\Foo\foo.exe",0"#).as_deref(),
            Some(r"C:\Program Files\Foo")
        );
        assert_eq!(location_from_icon(r"C:\Windows\System32\x.dll,1"), None);
        assert_eq!(location_from_icon(r"C:\x.exe"), None);
    }

    #[test]
    fn only_program_folders_are_measured() {
        assert!(location_is_measurable(r"C:\Program Files\Foo"));
        assert!(!location_is_measurable(r"C:\"));
        assert!(!location_is_measurable(r"C:\Program Files"));
        assert!(!location_is_measurable(r"C:\Windows\System32"));
        assert!(!location_is_measurable("relative\\path"));
    }

    #[test]
    fn unix_time_becomes_a_calendar_date() {
        assert_eq!(date_from_unix(0), "19700101");
        assert_eq!(date_from_unix(1_577_836_800), "20200101");
        assert_eq!(date_from_unix(1_709_164_800), "20240229");
    }

    #[test]
    fn directory_size_is_summed_and_bounded() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir(d.path().join("sub")).unwrap();
        std::fs::write(d.path().join("a.bin"), vec![0u8; 100]).unwrap();
        std::fs::write(d.path().join("sub").join("b.bin"), vec![0u8; 50]).unwrap();
        let m = measure_dir(d.path(), 1000, std::time::Duration::from_secs(5));
        assert_eq!(
            m,
            Measured {
                bytes: 150,
                complete: true
            }
        );
        let cut = measure_dir(d.path(), 1, std::time::Duration::from_secs(5));
        assert!(!cut.complete);
    }

    #[test]
    fn commands_with_control_characters_are_refused() {
        assert!(command_is_sane("MsiExec.exe /X{ABC}"));
        assert!(!command_is_sane(""));
        assert!(!command_is_sane("a.exe\r\nb.exe"));
        assert!(!command_is_sane(&"a".repeat(3000)));
    }
}
