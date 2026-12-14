use std::path::PathBuf;

/// Directory for HCleaner's own data (database, logs).
///
/// Order: `HCLEANER_DATA_DIR` override, `%LOCALAPPDATA%\HCleaner`, `$XDG_DATA_HOME/hcleaner`,
/// `$HOME/.local/share/hcleaner`.
pub fn app_data_dir() -> PathBuf {
    if let Some(p) = std::env::var_os("HCLEANER_DATA_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(p);
    }
    if let Some(p) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
        return PathBuf::from(p).join("HCleaner");
    }
    if let Some(p) = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        return PathBuf::from(p).join("hcleaner");
    }
    if let Some(p) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
        return PathBuf::from(p).join(".local/share/hcleaner");
    }
    std::env::temp_dir().join("hcleaner")
}
