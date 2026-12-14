//! Windows startup entries (Run keys and Startup folders) and their enabled state.
//!
//! Enabling/disabling uses the same mechanism as Task Manager's Startup tab: the
//! `StartupApproved` registry values. The original `Run` value or shortcut is never deleted
//! or edited, so every change is reversible. Only per-user entries can be changed; machine
//! entries are listed read-only (changing them needs administrator rights, which HCleaner
//! never asks for).

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StartupSource {
    /// `HKCU\...\Run`
    RunUser,
    /// `HKLM\...\Run` (read-only)
    RunMachine,
    /// The current user's Startup folder.
    FolderUser,
    /// The all-users Startup folder (read-only).
    FolderCommon,
}

impl StartupSource {
    pub fn code(&self) -> &'static str {
        match self {
            StartupSource::RunUser => "run_user",
            StartupSource::RunMachine => "run_machine",
            StartupSource::FolderUser => "folder_user",
            StartupSource::FolderCommon => "folder_common",
        }
    }
    pub fn can_toggle(&self) -> bool {
        matches!(self, StartupSource::RunUser | StartupSource::FolderUser)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupEntry {
    pub source: StartupSource,
    pub name: String,
    pub command: String,
    pub enabled: bool,
}

pub trait StartupBackend: Send + Sync {
    fn list(&self) -> Result<Vec<StartupEntry>, String>;
    /// Only per-user sources are accepted.
    fn set_enabled(&self, source: StartupSource, name: &str, enabled: bool) -> Result<(), String>;
}

/// `StartupApproved` data: the low bit of the first byte is set when the entry is disabled
/// (`02`/`06` enabled, `03`/`07` disabled). A missing or empty value means enabled.
pub fn approved_enabled(bytes: &[u8]) -> bool {
    bytes.first().is_none_or(|b| b & 1 == 0)
}

/// The 12-byte value Task Manager writes: state byte, 3 zero bytes, FILETIME of the change
/// (zero when enabling).
pub fn approved_value(enabled: bool, filetime: u64) -> [u8; 12] {
    let mut v = [0u8; 12];
    if enabled {
        v[0] = 0x02;
    } else {
        v[0] = 0x03;
        v[4..12].copy_from_slice(&filetime.to_le_bytes());
    }
    v
}

/// Windows FILETIME (100 ns ticks since 1601) for a Unix time in seconds.
pub fn filetime_from_unix(secs: u64) -> u64 {
    secs * 10_000_000 + 116_444_736_000_000_000
}

#[cfg(not(windows))]
#[derive(Debug, Default)]
pub struct SystemStartup;

#[cfg(not(windows))]
impl StartupBackend for SystemStartup {
    fn list(&self) -> Result<Vec<StartupEntry>, String> {
        Ok(Vec::new())
    }
    fn set_enabled(&self, _: StartupSource, _: &str, _: bool) -> Result<(), String> {
        Err("startup entries are only available on Windows".into())
    }
}

#[cfg(windows)]
pub use win::SystemStartup;

#[cfg(windows)]
mod win {
    use super::*;
    use std::path::PathBuf;
    use winreg::RegKey;
    use winreg::RegValue;
    use winreg::enums::{
        HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE, REG_BINARY,
    };

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";

    #[derive(Debug, Default)]
    pub struct SystemStartup;

    fn approved_key(hive: isize, sub: &str) -> Option<RegKey> {
        RegKey::predef(hive)
            .open_subkey_with_flags(format!(r"{APPROVED}\{sub}"), KEY_READ)
            .ok()
    }

    fn is_enabled(key: &Option<RegKey>, name: &str) -> bool {
        key.as_ref()
            .and_then(|k| k.get_raw_value(name).ok())
            .map(|v| approved_enabled(&v.bytes))
            .unwrap_or(true)
    }

    fn startup_dir(var: &str) -> Option<PathBuf> {
        std::env::var_os(var).map(|b| {
            PathBuf::from(b)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs")
                .join("Startup")
        })
    }

    fn list_run(
        hive: isize,
        source: StartupSource,
        approved_sub: &str,
        out: &mut Vec<StartupEntry>,
    ) {
        let Ok(run) = RegKey::predef(hive).open_subkey_with_flags(RUN, KEY_READ) else {
            return;
        };
        let approved = approved_key(hive, approved_sub);
        for item in run.enum_values().flatten() {
            let name = item.0;
            let command = run.get_value::<String, _>(&name).unwrap_or_default();
            out.push(StartupEntry {
                source,
                enabled: is_enabled(&approved, &name),
                name,
                command,
            });
        }
    }

    fn list_folder(
        dir: Option<PathBuf>,
        source: StartupSource,
        hive: isize,
        out: &mut Vec<StartupEntry>,
    ) {
        let Some(dir) = dir else { return };
        let Ok(rd) = std::fs::read_dir(&dir) else {
            return;
        };
        let approved = approved_key(hive, "StartupFolder");
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.eq_ignore_ascii_case("desktop.ini") || !e.path().is_file() {
                continue;
            }
            out.push(StartupEntry {
                source,
                enabled: is_enabled(&approved, &name),
                command: e.path().to_string_lossy().into_owned(),
                name,
            });
        }
    }

    impl StartupBackend for SystemStartup {
        fn list(&self) -> Result<Vec<StartupEntry>, String> {
            let mut out = Vec::new();
            list_run(HKEY_CURRENT_USER, StartupSource::RunUser, "Run", &mut out);
            list_run(
                HKEY_LOCAL_MACHINE,
                StartupSource::RunMachine,
                "Run",
                &mut out,
            );
            list_folder(
                startup_dir("APPDATA"),
                StartupSource::FolderUser,
                HKEY_CURRENT_USER,
                &mut out,
            );
            list_folder(
                startup_dir("PROGRAMDATA"),
                StartupSource::FolderCommon,
                HKEY_LOCAL_MACHINE,
                &mut out,
            );
            Ok(out)
        }

        fn set_enabled(
            &self,
            source: StartupSource,
            name: &str,
            enabled: bool,
        ) -> Result<(), String> {
            let sub = match source {
                StartupSource::RunUser => "Run",
                StartupSource::FolderUser => "StartupFolder",
                _ => return Err("this entry cannot be changed without administrator rights".into()),
            };
            let secs = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let value = approved_value(enabled, filetime_from_unix(secs));
            let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
                .create_subkey_with_flags(format!(r"{APPROVED}\{sub}"), KEY_SET_VALUE)
                .map_err(|e| e.to_string())?;
            key.set_raw_value(
                name,
                &RegValue {
                    bytes: value.to_vec(),
                    vtype: REG_BINARY,
                },
            )
            .map_err(|e| e.to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approved_state_follows_the_low_bit() {
        assert!(approved_enabled(&[0x02]));
        assert!(approved_enabled(&[0x06]));
        assert!(!approved_enabled(&[0x03]));
        assert!(!approved_enabled(&[0x07, 0, 0, 0]));
        assert!(approved_enabled(&[]));
    }

    #[test]
    fn written_values_round_trip() {
        let on = approved_value(true, 123);
        let off = approved_value(false, 123);
        assert!(approved_enabled(&on));
        assert!(!approved_enabled(&off));
        assert_eq!(on.len(), 12);
        assert_eq!(&on[4..], &[0u8; 8]);
        assert_eq!(u64::from_le_bytes(off[4..12].try_into().unwrap()), 123);
    }

    #[test]
    fn filetime_epoch_offset() {
        assert_eq!(filetime_from_unix(0), 116_444_736_000_000_000);
        assert_eq!(filetime_from_unix(1), 116_444_736_010_000_000);
    }

    #[test]
    fn only_user_sources_can_be_toggled() {
        assert!(StartupSource::RunUser.can_toggle());
        assert!(StartupSource::FolderUser.can_toggle());
        assert!(!StartupSource::RunMachine.can_toggle());
        assert!(!StartupSource::FolderCommon.can_toggle());
    }
}
