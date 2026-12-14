//! `hcleaner-cli` (v0.1.0): read-only. It can scan and show history; it can never clean.
//! Cleanup always goes through the desktop app's preview and confirmation.

use hcleaner_service::{AppService, ServiceOptions};
use std::process::ExitCode;

const USAGE: &str = "HCleaner CLI (read-only)\n\n\
USAGE:\n  hcleaner-cli --version\n  hcleaner-cli scan [--category <name>] [--format text|json]\n  hcleaner-cli scan --dry-run [--format text|json]\n  hcleaner-cli history [--limit <n>] [--format text|json]\n  hcleaner-cli analyze | duplicates   (not implemented in v0.1.0)\n\n\
`scan --dry-run` is the same read-only scan: nothing is ever modified by this tool.\n";

#[derive(Debug, PartialEq, Eq)]
enum Cmd {
    Version,
    Help,
    Scan {
        category: Option<String>,
        json: bool,
    },
    History {
        limit: u32,
        json: bool,
    },
    NotImplemented(String),
}

fn parse(args: &[String]) -> Result<Cmd, String> {
    let mut it = args.iter().peekable();
    let Some(first) = it.next() else {
        return Ok(Cmd::Help);
    };
    match first.as_str() {
        "--version" | "-V" | "version" => Ok(Cmd::Version),
        "--help" | "-h" | "help" => Ok(Cmd::Help),
        "analyze" | "duplicates" => Ok(Cmd::NotImplemented(first.clone())),
        "scan" | "history" => {
            let (mut category, mut json, mut limit) = (None, false, 20u32);
            while let Some(a) = it.next() {
                match a.as_str() {
                    "--dry-run" => {}
                    "--format" => match it.next().map(String::as_str) {
                        Some("json") => json = true,
                        Some("text") => json = false,
                        other => {
                            return Err(format!("--format expects text or json, got {other:?}"));
                        }
                    },
                    "--category" => {
                        category = Some(it.next().ok_or("--category needs a value")?.to_lowercase())
                    }
                    "--limit" => {
                        limit = it
                            .next()
                            .ok_or("--limit needs a value")?
                            .parse()
                            .map_err(|_| "--limit must be a number")?;
                    }
                    other => return Err(format!("unknown option `{other}`")),
                }
            }
            if first == "scan" {
                Ok(Cmd::Scan { category, json })
            } else {
                Ok(Cmd::History { limit, json })
            }
        }
        other => Err(format!("unknown command `{other}`")),
    }
}

fn human(bytes: u64) -> String {
    const U: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = bytes as f64;
    let mut i = 0;
    while v >= 1024.0 && i < U.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{bytes} B")
    } else {
        format!("{v:.1} {}", U[i])
    }
}

fn run(cmd: Cmd) -> Result<(), String> {
    match cmd {
        Cmd::Version => println!("hcleaner-cli {}", env!("CARGO_PKG_VERSION")),
        Cmd::Help => print!("{USAGE}"),
        Cmd::NotImplemented(name) => return Err(format!("`{name}` is not implemented in v0.1.0")),
        Cmd::Scan { category, json } => {
            let svc = AppService::new(ServiceOptions::system()).map_err(|e| e.to_string())?;
            let mut r = svc.start_scan(&|_| {}).map_err(|e| e.to_string())?;
            if let Some(c) = &category {
                let c = c.to_lowercase();
                r.items
                    .retain(|i| format!("{:?}", i.category).to_lowercase().contains(&c));
            }
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&r).map_err(|e| e.to_string())?
                );
            } else {
                for i in &r.items {
                    println!(
                        "{:>10}  {:<14} {}",
                        human(i.logical_bytes),
                        format!("{:?}", i.risk),
                        i.path
                    );
                }
                let total: u64 = r.items.iter().map(|i| i.logical_bytes).sum();
                println!(
                    "\n{} items, {} (read-only scan, nothing was changed)",
                    r.items.len(),
                    human(total)
                );
            }
        }
        Cmd::History { limit, json } => {
            let svc = AppService::new(ServiceOptions::system()).map_err(|e| e.to_string())?;
            let h = svc.history(limit, 0).map_err(|e| e.to_string())?;
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&h).map_err(|e| e.to_string())?
                );
            } else if h.is_empty() {
                println!("No cleanup history yet.");
            } else {
                for c in h {
                    println!(
                        "{}  {}  recycled {} items ({}), skipped {}, failed {}",
                        c.started_unix,
                        if c.dry_run { "dry-run" } else { "cleanup" },
                        c.recycled_items,
                        human(c.recycled_bytes),
                        c.skipped_items,
                        c.failed_items
                    );
                }
            }
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match parse(&args).and_then(run) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}\n\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn p(s: &str) -> Result<Cmd, String> {
        parse(&s.split_whitespace().map(String::from).collect::<Vec<_>>())
    }
    #[test]
    fn parses_commands() {
        assert_eq!(p("--version").unwrap(), Cmd::Version);
        assert_eq!(p("").unwrap(), Cmd::Help);
        assert_eq!(
            p("scan --dry-run --format json").unwrap(),
            Cmd::Scan {
                category: None,
                json: true
            }
        );
        assert_eq!(
            p("scan --category Browser").unwrap(),
            Cmd::Scan {
                category: Some("browser".into()),
                json: false
            }
        );
        assert_eq!(
            p("history --limit 5").unwrap(),
            Cmd::History {
                limit: 5,
                json: false
            }
        );
        assert_eq!(p("analyze").unwrap(), Cmd::NotImplemented("analyze".into()));
    }
    #[test]
    fn rejects_bad_input_and_has_no_clean_command() {
        assert!(p("clean").is_err(), "the CLI never cleans");
        assert!(p("delete --force").is_err());
        assert!(p("scan --format xml").is_err());
        assert!(p("scan --limit").is_err());
        assert!(p("history --limit abc").is_err());
    }
    #[test]
    fn formats_sizes() {
        assert_eq!(human(0), "0 B");
        assert_eq!(human(1536), "1.5 KB");
        assert_eq!(human(5 * 1024 * 1024 * 1024), "5.0 GB");
    }
}
