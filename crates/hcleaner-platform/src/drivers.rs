//! Installed drivers and the driver updates that Windows Update offers. Everything here is
//! read-only: HCleaner never downloads or installs a driver. Installing happens in Windows
//! Update ("optional updates"); rolling back happens in Device Manager.

use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledDriver {
    pub name: String,
    pub version: String,
    /// `YYYYMMDD` or empty.
    pub date: String,
    pub manufacturer: String,
    /// Windows device class (`MEDIA`, `NET`, ...), upper-case.
    pub class: String,
    pub device_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriverUpdate {
    pub title: String,
    pub class: String,
    pub manufacturer: String,
    pub model: String,
    pub version: String,
    pub date: String,
    pub hardware_id: String,
}

pub trait DriversBackend: Send + Sync {
    fn installed(&self) -> Result<Vec<InstalledDriver>, String>;
    /// Driver updates offered by Windows Update that are not installed. Needs the network.
    fn available(&self) -> Result<Vec<DriverUpdate>, String>;
}

fn rows(text: &str) -> Vec<Value> {
    let t = text.trim().trim_start_matches('\u{feff}');
    if t.is_empty() {
        return Vec::new();
    }
    match serde_json::from_str::<Value>(t) {
        Ok(Value::Array(a)) => a,
        Ok(v @ Value::Object(_)) => vec![v],
        _ => Vec::new(),
    }
}

fn s(v: &Value, k: &str) -> String {
    v.get(k)
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string()
}

pub fn parse_installed(text: &str) -> Vec<InstalledDriver> {
    rows(text)
        .iter()
        .filter_map(|v| {
            let name = s(v, "name");
            let device_id = s(v, "deviceId");
            (!name.is_empty() && !device_id.is_empty()).then(|| InstalledDriver {
                name,
                version: s(v, "version"),
                date: s(v, "date"),
                manufacturer: s(v, "manufacturer"),
                class: s(v, "class").to_uppercase(),
                device_id,
            })
        })
        .collect()
}

/// Last whitespace-separated token that looks like `1.2.3` (at least two dots, digits only).
pub fn version_from_title(title: &str) -> String {
    title
        .split(|c: char| c.is_whitespace() || c == ',' || c == '(' || c == ')')
        .rev()
        .find(|tok| {
            tok.matches('.').count() >= 2
                && tok.chars().all(|c| c.is_ascii_digit() || c == '.')
                && !tok.starts_with('.')
                && !tok.ends_with('.')
        })
        .unwrap_or("")
        .to_string()
}

pub fn parse_updates(text: &str) -> Vec<DriverUpdate> {
    rows(text)
        .iter()
        .filter_map(|v| {
            let title = s(v, "title");
            (!title.is_empty()).then(|| DriverUpdate {
                version: version_from_title(&title),
                class: s(v, "class").to_uppercase(),
                manufacturer: s(v, "manufacturer"),
                model: s(v, "model"),
                date: s(v, "date"),
                hardware_id: s(v, "hardwareId"),
                title,
            })
        })
        .collect()
}

/// Display category of a Windows device class.
pub fn category(class: &str) -> &'static str {
    match class.to_uppercase().as_str() {
        "MEDIA" | "AUDIOENDPOINT" => "audio",
        "BLUETOOTH" => "bluetooth",
        "NET" | "NETWORK" => "network",
        "DISPLAY" | "MONITOR" => "display",
        "USB" => "usb",
        "HIDCLASS" | "KEYBOARD" | "MOUSE" => "input",
        "DISKDRIVE" | "SCSIADAPTER" | "HDC" | "STORAGEVOLUME" | "NVME" => "storage",
        "PROCESSOR" => "processor",
        "CAMERA" | "IMAGE" => "camera",
        "SYSTEM" | "FIRMWARE" | "SOFTWAREDEVICE" => "system",
        "PRINTER" | "PRINTQUEUE" => "printer",
        _ => "other",
    }
}

/// Whether an offered update targets this installed device (hardware id is a prefix of the
/// device instance id, case-insensitive).
pub fn update_matches(device_id: &str, hardware_id: &str) -> bool {
    let h = hardware_id.trim();
    h.len() >= 8 && device_id.to_uppercase().starts_with(&h.to_uppercase())
}

#[cfg(not(windows))]
#[derive(Debug, Default)]
pub struct SystemDrivers;

#[cfg(not(windows))]
impl DriversBackend for SystemDrivers {
    fn installed(&self) -> Result<Vec<InstalledDriver>, String> {
        Err("only available on Windows".into())
    }
    fn available(&self) -> Result<Vec<DriverUpdate>, String> {
        Err("only available on Windows".into())
    }
}

#[cfg(windows)]
pub use win::SystemDrivers;

#[cfg(windows)]
mod win {
    use super::*;
    use std::io::Read;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    // Fixed scripts: no user input is ever interpolated into them.
    const INSTALLED: &str = "$ErrorActionPreference='Stop';[Console]::OutputEncoding=[Text.Encoding]::UTF8;\
Get-CimInstance Win32_PnPSignedDriver | Where-Object { $_.DeviceName } | ForEach-Object { [pscustomobject]@{ \
name=$_.DeviceName; version=$_.DriverVersion; date=$(if($_.DriverDate){$_.DriverDate.ToString('yyyyMMdd')}else{''}); \
manufacturer=$_.Manufacturer; class=$_.DeviceClass; deviceId=$_.DeviceID } } | ConvertTo-Json -Compress";

    const AVAILABLE: &str = "$ErrorActionPreference='Stop';[Console]::OutputEncoding=[Text.Encoding]::UTF8;\
$s=New-Object -ComObject Microsoft.Update.Session;\
$r=$s.CreateUpdateSearcher().Search(\"IsInstalled=0 and Type='Driver'\");\
@($r.Updates | ForEach-Object { [pscustomobject]@{ title=$_.Title; class=$_.DriverClass; manufacturer=$_.DriverManufacturer; \
model=$_.DriverModel; date=$_.DriverVerDate.ToString('yyyyMMdd'); hardwareId=$_.DriverHardwareID } }) | ConvertTo-Json -Compress";

    fn powershell(script: &str, limit: Duration) -> Result<String, String> {
        let mut child = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| e.to_string())?;
        let mut out = child.stdout.take().ok_or("no output")?;
        let reader = std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = out.read_to_end(&mut buf);
            buf
        });
        let start = Instant::now();
        let status = loop {
            match child.try_wait().map_err(|e| e.to_string())? {
                Some(st) => break st,
                None if start.elapsed() > limit => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("timeout".into());
                }
                None => std::thread::sleep(Duration::from_millis(200)),
            }
        };
        let bytes = reader.join().unwrap_or_default();
        if !status.success() {
            return Err("windows_update_unavailable".into());
        }
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    #[derive(Debug, Default)]
    pub struct SystemDrivers;

    impl DriversBackend for SystemDrivers {
        fn installed(&self) -> Result<Vec<InstalledDriver>, String> {
            powershell(INSTALLED, Duration::from_secs(60)).map(|t| parse_installed(&t))
        }
        fn available(&self) -> Result<Vec<DriverUpdate>, String> {
            powershell(AVAILABLE, Duration::from_secs(150)).map(|t| parse_updates(&t))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_drivers_parse_from_one_object_or_an_array() {
        let one = r#"{"name":"Realtek Audio","version":"6.0.1.2","date":"20260414","manufacturer":"Realtek","class":"media","deviceId":"HDAUDIO\\FUNC_01"}"#;
        let v = parse_installed(one);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].class, "MEDIA");
        let many = format!("[{one},{{\"name\":\"\",\"deviceId\":\"x\"}}]");
        assert_eq!(parse_installed(&many).len(), 1);
        assert!(parse_installed("").is_empty());
        assert!(parse_installed("garbage").is_empty());
    }

    #[test]
    fn versions_are_taken_from_update_titles() {
        assert_eq!(
            version_from_title("NVIDIA - Display - 32.0.15.6094"),
            "32.0.15.6094"
        );
        assert_eq!(
            version_from_title("Realtek(R) Audio - 6.0.9977.1 (x64)"),
            "6.0.9977.1"
        );
        assert_eq!(version_from_title("Some driver"), "");
        assert_eq!(version_from_title("Intel 1.2"), "");
    }

    #[test]
    fn updates_parse_and_match_devices() {
        let t = r#"[{"title":"MediaTek - Bluetooth - 1.1148.0.639","class":"Bluetooth","manufacturer":"MediaTek","model":"M","date":"20261007","hardwareId":"USB\\VID_0E8D&PID_0616"}]"#;
        let u = parse_updates(t);
        assert_eq!(u[0].version, "1.1148.0.639");
        assert_eq!(u[0].class, "BLUETOOTH");
        assert!(update_matches(
            r"usb\vid_0e8d&pid_0616\6&1a2b",
            &u[0].hardware_id
        ));
        assert!(!update_matches(
            r"USB\VID_1111&PID_0616\1",
            &u[0].hardware_id
        ));
        assert!(!update_matches("anything", "short"));
    }

    #[test]
    fn classes_map_to_categories() {
        assert_eq!(category("media"), "audio");
        assert_eq!(category("Net"), "network");
        assert_eq!(category("DISPLAY"), "display");
        assert_eq!(category("weird"), "other");
    }
}
