//! Advisory helpers: biggest memory users, Windows Settings shortcuts and `winget` upgrade
//! listing. Nothing here changes the system on its own: shortcuts only open a Windows page, and
//! an upgrade only starts `winget` in its own visible window after the user confirmed it.

use serde::Serialize;
use sysinfo::{ProcessesToUpdate, System};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessUsage {
    pub name: String,
    pub memory_bytes: u64,
    pub count: u32,
}

/// The `limit` programs using the most memory (processes with the same name are summed).
pub fn top_processes(limit: usize) -> Vec<ProcessUsage> {
    let Ok(mut sys) = System::new() else {
        return Vec::new();
    };
    sys.refresh_processes(ProcessesToUpdate::All, true);
    group_processes(
        sys.processes()
            .values()
            .map(|p| (p.name().to_string_lossy().to_string(), p.memory())),
        limit,
    )
}

fn group_processes(items: impl Iterator<Item = (String, u64)>, limit: usize) -> Vec<ProcessUsage> {
    let mut map: std::collections::HashMap<String, (u64, u32)> = Default::default();
    for (name, mem) in items {
        let e = map.entry(name).or_default();
        e.0 += mem;
        e.1 += 1;
    }
    let mut v: Vec<ProcessUsage> = map
        .into_iter()
        .map(|(name, (memory_bytes, count))| ProcessUsage {
            name,
            memory_bytes,
            count,
        })
        .collect();
    v.sort_by(|a, b| {
        b.memory_bytes
            .cmp(&a.memory_bytes)
            .then(a.name.cmp(&b.name))
    });
    v.truncate(limit);
    v
}

/// Windows pages HCleaner may open. The UI sends only the code; the command is fixed here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Power,
    StorageSense,
    StartupApps,
    BackgroundApps,
    WindowsUpdate,
    OptionalUpdates,
    DeviceManager,
}

impl Target {
    pub const ALL: [Target; 7] = [
        Target::Power,
        Target::StorageSense,
        Target::StartupApps,
        Target::BackgroundApps,
        Target::WindowsUpdate,
        Target::OptionalUpdates,
        Target::DeviceManager,
    ];

    pub fn code(&self) -> &'static str {
        match self {
            Target::Power => "power",
            Target::StorageSense => "storage_sense",
            Target::StartupApps => "startup_apps",
            Target::BackgroundApps => "background_apps",
            Target::WindowsUpdate => "windows_update",
            Target::OptionalUpdates => "optional_updates",
            Target::DeviceManager => "device_manager",
        }
    }

    pub fn from_code(code: &str) -> Option<Target> {
        Target::ALL.into_iter().find(|t| t.code() == code)
    }

    pub fn command(&self) -> &'static str {
        match self {
            Target::Power => "ms-settings:powersleep",
            Target::StorageSense => "ms-settings:storagesense",
            Target::StartupApps => "ms-settings:startupapps",
            Target::BackgroundApps => "ms-settings:privacy-backgroundapps",
            Target::WindowsUpdate => "ms-settings:windowsupdate",
            Target::OptionalUpdates => "ms-settings:windowsupdate-optionalupdates",
            Target::DeviceManager => "devmgmt.msc",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppUpdate {
    pub id: String,
    pub name: String,
    pub version: String,
    pub available: String,
}

/// Error text meaning "winget is not installed".
pub const WINGET_MISSING: &str = "winget_missing";

pub trait ToolsBackend: Send + Sync {
    fn open(&self, target: Target) -> Result<(), String>;
    fn upgrades(&self) -> Result<Vec<AppUpdate>, String>;
    /// Starts `winget upgrade` for one package in its own window; does not wait.
    fn start_upgrade(&self, id: &str) -> Result<(), String>;
}

/// A package id is made of letters, digits and `. _ + -` only.
pub fn id_is_valid(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '+' | '-'))
}

/// Parses the table printed by `winget upgrade`. Columns are found from the dashed line, so
/// the header text can be in any language: Name, Id, Version, Available, [Source].
pub fn parse_winget_upgrades(text: &str) -> Vec<AppUpdate> {
    let lines: Vec<&str> = text.lines().map(|l| l.trim_end_matches('\r')).collect();
    let Some(dash) = lines.iter().position(|l| {
        let t = l.trim();
        t.len() >= 10 && t.chars().all(|c| c == '-')
    }) else {
        return Vec::new();
    };
    if dash == 0 {
        return Vec::new();
    }
    let header: Vec<char> = lines[dash - 1].chars().collect();
    let mut starts = Vec::new();
    for (i, c) in header.iter().enumerate() {
        let prev_blank = i == 0 || header[i - 1] == ' ';
        let prev2_blank = i < 2 || (header[i - 1] == ' ' && header[i - 2] == ' ');
        if *c != ' ' && prev_blank && (i == 0 || prev2_blank) {
            starts.push(i);
        }
    }
    if starts.len() < 4 {
        return Vec::new();
    }
    let cell = |chars: &[char], n: usize| -> String {
        let from = starts[n].min(chars.len());
        let to = starts
            .get(n + 1)
            .copied()
            .unwrap_or(chars.len())
            .min(chars.len());
        chars[from..to]
            .iter()
            .collect::<String>()
            .trim()
            .to_string()
    };
    let mut out = Vec::new();
    for line in &lines[dash + 1..] {
        if line.trim().is_empty() {
            break;
        }
        let chars: Vec<char> = line.chars().collect();
        let (name, id, version, available) = (
            cell(&chars, 0),
            cell(&chars, 1),
            cell(&chars, 2),
            cell(&chars, 3),
        );
        if id_is_valid(&id) && !available.is_empty() {
            out.push(AppUpdate {
                id,
                name,
                version,
                available,
            });
        }
    }
    out
}

#[cfg(not(windows))]
#[derive(Debug, Default)]
pub struct SystemTools;

#[cfg(not(windows))]
impl ToolsBackend for SystemTools {
    fn open(&self, _: Target) -> Result<(), String> {
        Err("only available on Windows".into())
    }
    fn upgrades(&self) -> Result<Vec<AppUpdate>, String> {
        Ok(Vec::new())
    }
    fn start_upgrade(&self, _: &str) -> Result<(), String> {
        Err("only available on Windows".into())
    }
}

#[cfg(windows)]
pub use win::SystemTools;

#[cfg(windows)]
mod win {
    use super::*;
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    #[derive(Debug, Default)]
    pub struct SystemTools;

    impl ToolsBackend for SystemTools {
        fn open(&self, target: Target) -> Result<(), String> {
            Command::new("cmd")
                .args(["/C", "start", "", target.command()])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .map(|_| ())
                .map_err(|e| e.to_string())
        }

        fn upgrades(&self) -> Result<Vec<AppUpdate>, String> {
            let out = Command::new("winget")
                .args([
                    "upgrade",
                    "--accept-source-agreements",
                    "--disable-interactivity",
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .map_err(|e| {
                    if e.kind() == std::io::ErrorKind::NotFound {
                        WINGET_MISSING.to_string()
                    } else {
                        e.to_string()
                    }
                })?;
            Ok(parse_winget_upgrades(&String::from_utf8_lossy(&out.stdout)))
        }

        fn start_upgrade(&self, id: &str) -> Result<(), String> {
            if !id_is_valid(id) {
                return Err("invalid package id".into());
            }
            Command::new("cmd")
                .args(["/C", "start", "", "winget", "upgrade", "--id", id])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .map(|_| ())
                .map_err(|e| e.to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "\\\r   \r\nName            Id                Version   Available  Source\r\n-----------------------------------------------------------\r\n7-Zip           7zip.7zip         23.01     24.08      winget\r\nGit             Git.Git           2.44.0    2.47.1     winget\r\nBad one         x y z             1         2          winget\r\n\r\n3 upgrades available.\r\n";

    #[test]
    fn winget_table_is_parsed_by_column_position() {
        let v = parse_winget_upgrades(TABLE);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].id, "7zip.7zip");
        assert_eq!(v[0].name, "7-Zip");
        assert_eq!(v[0].version, "23.01");
        assert_eq!(v[1].available, "2.47.1");
    }

    #[test]
    fn no_table_means_no_updates() {
        assert!(parse_winget_upgrades("").is_empty());
        assert!(
            parse_winget_upgrades("No installed package found matching input criteria.").is_empty()
        );
    }

    #[test]
    fn package_ids_are_restricted() {
        assert!(id_is_valid("Microsoft.PowerToys"));
        assert!(!id_is_valid("a b"));
        assert!(!id_is_valid("a&calc"));
        assert!(!id_is_valid(""));
    }

    #[test]
    fn targets_round_trip_and_unknown_codes_are_rejected() {
        for t in Target::ALL {
            assert_eq!(Target::from_code(t.code()), Some(t));
        }
        assert_eq!(Target::from_code("calc.exe"), None);
    }

    #[test]
    fn processes_are_grouped_and_ranked() {
        let v = group_processes(
            [
                ("a".to_string(), 5),
                ("b".to_string(), 9),
                ("a".to_string(), 6),
            ]
            .into_iter(),
            1,
        );
        assert_eq!(v.len(), 1);
        assert_eq!(
            (v[0].name.as_str(), v[0].memory_bytes, v[0].count),
            ("a", 11, 2)
        );
    }
}
