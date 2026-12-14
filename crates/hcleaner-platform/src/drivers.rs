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

/// A driver published in the Microsoft Update Catalog for one hardware id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogHit {
    /// The hardware id that was searched (e.g. `PCI\VEN_10DE&DEV_2584`).
    pub hardware_id: String,
    pub title: String,
    pub version: String,
    /// `YYYYMMDD`.
    pub date: String,
}

pub trait DriversBackend: Send + Sync {
    fn installed(&self) -> Result<Vec<InstalledDriver>, String>;
    /// Driver updates offered by Windows Update that are not installed. Needs the network.
    fn available(&self) -> Result<Vec<DriverUpdate>, String>;
    /// Looks the hardware ids up in the Microsoft Update Catalog (read-only web search).
    /// Returns what was found even if the lookup was cut short by the time limit.
    fn catalog(&self, hardware_ids: &[String]) -> Result<Vec<CatalogHit>, String>;
}

/// Hardware id used to search the catalog: the device instance id up to and including the
/// `DEV_` / `PID_` part (`PCI\VEN_10DE&DEV_2584&SUBSYS_..\4&..` -> `PCI\VEN_10DE&DEV_2584`).
/// Only PCI, USB and HDAUDIO devices have such ids; anything else (or anything with unusual
/// characters) returns `None`.
pub fn catalog_hardware_id(device_id: &str) -> Option<String> {
    let first = device_id.split('\\').take(2).collect::<Vec<_>>();
    let (bus, rest) = (first.first()?.to_uppercase(), first.get(1)?);
    if !matches!(bus.as_str(), "PCI" | "USB" | "HDAUDIO") {
        return None;
    }
    let mut kept = Vec::new();
    let mut done = false;
    for tok in rest.split('&') {
        kept.push(tok);
        if tok.to_uppercase().starts_with("DEV_") || tok.to_uppercase().starts_with("PID_") {
            done = true;
            break;
        }
    }
    let id = format!("{bus}\\{}", kept.join("&")).to_uppercase();
    (done
        && id.len() <= 80
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_&\\.-".contains(c)))
    .then_some(id)
}

/// Compares dotted numeric versions (`1.2.10` > `1.2.9`); non-numeric parts count as 0.
pub fn version_newer(candidate: &str, installed: &str) -> bool {
    let nums = |v: &str| {
        v.split('.')
            .map(|p| p.trim().parse::<u64>().unwrap_or(0))
            .collect::<Vec<_>>()
    };
    let (a, b) = (nums(candidate), nums(installed));
    let n = a.len().max(b.len());
    for i in 0..n {
        let (x, y) = (
            a.get(i).copied().unwrap_or(0),
            b.get(i).copied().unwrap_or(0),
        );
        if x != y {
            return x > y;
        }
    }
    false
}

fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&amp;", "&")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn mdy_to_ymd(d: &str) -> String {
    let p: Vec<&str> = d.trim().split('/').collect();
    match p.as_slice() {
        [m, day, y] if y.len() == 4 => {
            match (m.parse::<u32>(), day.parse::<u32>(), y.parse::<u32>()) {
                (Ok(m), Ok(d), Ok(y)) => format!("{y:04}{m:02}{d:02}"),
                _ => String::new(),
            }
        }
        _ => String::new(),
    }
}

/// Parses the helper's output: `###HC <hardware id>` lines followed by catalog result rows.
/// Only driver rows for Windows 10/11 with a dotted version and a date are kept.
pub fn parse_catalog(text: &str) -> Vec<CatalogHit> {
    let mut out = Vec::new();
    let mut current = String::new();
    for line in text.lines() {
        if let Some(id) = line.strip_prefix("###HC ") {
            current = id.trim().to_string();
            continue;
        }
        if current.is_empty() || !line.contains("<td") {
            continue;
        }
        let cells: Vec<String> = line.split("<td").skip(1).map(strip_tags).collect();
        // Columns: checkbox, title, products, classification, date, version, size.
        let [_, title, products, class, date, version, ..] = cells.as_slice() else {
            continue;
        };
        let date = mdy_to_ymd(date);
        let windows = products.contains("Windows 10") || products.contains("Windows 11");
        if class.starts_with("Drivers")
            && windows
            && !date.is_empty()
            && version.matches('.').count() >= 2
        {
            out.push(CatalogHit {
                hardware_id: current.clone(),
                title: title.clone(),
                version: version.clone(),
                date,
            });
        }
    }
    out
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
    fn catalog(&self, _: &[String]) -> Result<Vec<CatalogHit>, String> {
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

    // Hardware ids arrive through the environment (never inside the script text) and are
    // checked again here against a strict pattern.
    const CATALOG: &str = "$ErrorActionPreference='Continue';[Console]::OutputEncoding=[Text.Encoding]::UTF8;\
foreach($id in ($env:HC_HWIDS -split '\\|')){ if($id -notmatch '^[A-Za-z0-9_&\\\\.-]+$'){continue}; \
try{ $r=Invoke-WebRequest -Uri ('https://www.catalog.update.microsoft.com/Search.aspx?q='+[uri]::EscapeDataString($id)) -UseBasicParsing -TimeoutSec 20; \
'###HC '+$id; [regex]::Matches($r.Content,'<tr id=\"[0-9a-f-]+_R\\d+\".*?</tr>','Singleline') | ForEach-Object { $_.Value -replace '\\s+',' ' } } catch {} }";

    fn powershell(
        script: &str,
        limit: Duration,
        env: Option<&str>,
        partial_ok: bool,
    ) -> Result<String, String> {
        let mut cmd = Command::new("powershell");
        if let Some(e) = env {
            cmd.env("HC_HWIDS", e);
        }
        let mut child = cmd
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
                    if partial_ok {
                        let bytes = reader.join().unwrap_or_default();
                        return Ok(String::from_utf8_lossy(&bytes).into_owned());
                    }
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
            powershell(INSTALLED, Duration::from_secs(60), None, false).map(|t| parse_installed(&t))
        }
        fn available(&self) -> Result<Vec<DriverUpdate>, String> {
            powershell(AVAILABLE, Duration::from_secs(150), None, false).map(|t| parse_updates(&t))
        }
        fn catalog(&self, ids: &[String]) -> Result<Vec<CatalogHit>, String> {
            let list = ids.join("|");
            powershell(CATALOG, Duration::from_secs(120), Some(&list), true)
                .map(|t| parse_catalog(&t))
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
    fn catalog_ids_are_derived_from_device_ids() {
        assert_eq!(
            catalog_hardware_id(r"PCI\VEN_10DE&DEV_2584&SUBSYS_12345678&REV_A1\4&2B&0&0008")
                .as_deref(),
            Some(r"PCI\VEN_10DE&DEV_2584")
        );
        assert_eq!(
            catalog_hardware_id(r"USB\VID_0E8D&PID_0616\6&1A").as_deref(),
            Some(r"USB\VID_0E8D&PID_0616")
        );
        assert_eq!(
            catalog_hardware_id(r"HDAUDIO\FUNC_01&VEN_10EC&DEV_0295&SUBSYS_1&REV_1000\5&1")
                .as_deref(),
            Some(r"HDAUDIO\FUNC_01&VEN_10EC&DEV_0295")
        );
        assert_eq!(catalog_hardware_id(r"SWD\MMDEVAPI\X"), None);
        assert_eq!(catalog_hardware_id(r"ACPI\PNP0A08\0"), None);
        assert_eq!(catalog_hardware_id(r"PCI\VEN_10DE&NOPE\1"), None);
    }

    #[test]
    fn versions_compare_numerically() {
        assert!(version_newer("1.2.10", "1.2.9"));
        assert!(!version_newer("1.2", "1.2.0"));
        assert!(!version_newer("1.0.0.1", "2.0"));
        assert!(version_newer("32.0.16.2140", "32.0.15.9999"));
    }

    #[test]
    fn catalog_rows_are_parsed_and_filtered() {
        let row = |title: &str, products: &str, class: &str, date: &str, ver: &str| {
            format!(
                "<tr id=\"abc_R0\"><td></td><td>{title}</td><td>{products}</td><td>{class}</td><td>{date}</td><td>{ver}</td><td>1 MB</td></tr>"
            )
        };
        let text = format!(
            "###HC PCI\\VEN_10DE&DEV_2584\n{}\n{}\n{}\n{}",
            row(
                "NVIDIA &amp; Display",
                "Windows 11 Client, version 25H2",
                "Drivers (Video)",
                "7/21/2026",
                "32.0.16.1088"
            ),
            row("Old", "Windows 7", "Drivers (Video)", "1/1/2010", "1.0.0.0"),
            row("Tool", "Windows 11", "Updates", "7/21/2026", "1.2.3"),
            row(
                "NoVersion",
                "Windows 11",
                "Drivers (Net)",
                "7/21/2026",
                "n/a"
            ),
        );
        let hits = parse_catalog(&text);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].hardware_id, r"PCI\VEN_10DE&DEV_2584");
        assert_eq!(hits[0].title, "NVIDIA & Display");
        assert_eq!(hits[0].date, "20260721");
        assert_eq!(hits[0].version, "32.0.16.1088");
        assert!(parse_catalog("garbage").is_empty());
    }

    #[test]
    fn classes_map_to_categories() {
        assert_eq!(category("media"), "audio");
        assert_eq!(category("Net"), "network");
        assert_eq!(category("DISPLAY"), "display");
        assert_eq!(category("weird"), "other");
    }
}
