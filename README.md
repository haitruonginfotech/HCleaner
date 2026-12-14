<p align="center">
  <img src="docs/assets/hcleaner-banner.svg" alt="HCleaner — Disk cleanup for Windows 11. See what takes up space. Choose what goes." width="920" />
</p>

<p align="center">
  <img src="docs/assets/hcleaner-badges.svg" alt="Planning stage. Target Windows 11. Planned stack Rust and Tauri. Local first." width="470" />
</p>

<p align="center">
  <a href="#overview">Overview</a> •
  <a href="#features">Features</a> •
  <a href="#architecture">Architecture</a> •
  <a href="#roadmap">Roadmap</a> •
  <a href="https://github.com/haitruonginfotech/HCleaner/releases">Releases</a> •
  <a href="https://github.com/haitruonginfotech/HCleaner/issues">Issues</a>
</p>

---

## Overview

**HCleaner** is a planned Windows 11 desktop utility for finding temporary files, browser caches and build artifacts across local projects.

> **See what takes up space. Choose what goes.**

**Project status — Planning.** No installer is available yet. The existing Shopify theme files in this repository are unrelated to the desktop application.

## Why HCleaner?

A Rust build directory can take up gigabytes. Before clearing it, you might want to know which project owns it and what the next build will need to recreate.

| Question | What HCleaner will show |
| --- | --- |
| Which project owns this folder? | The project root and the manifest used to identify it |
| What happens if I remove it? | Why it was flagged and what may need rebuilding or downloading |
| Can I keep it out of future scans? | File and folder exclusions saved locally |
| How much space did I recover? | Measured free space changes separately from bytes moved to the Recycle Bin |

## Features

| Area | Planned behavior |
| --- | --- |
| Quick Clean | Scan user temp files without modifying them. Review paths, sizes and timestamps before confirming. |
| Browser Cleaner | Separate cached files from cookies, passwords and active sessions. |
| Developer Cleaner | Group Rust `target`, Node.js `node_modules` and Next.js `.next` by verified project. Require manual selection. |
| Disk Analyzer | Explore large folders in a treemap and compare duplicate files by content. |
| Cleanup History | Record completed, skipped and failed items locally. |

## Architecture

The proposed desktop app uses React and TypeScript for the interface. Rust owns the scan results and validates each cleanup request.

```mermaid
flowchart TD
    UI["Desktop UI"] -->|Scan| Scanner["Rust scanner"]
    Scanner --> Preview["Review files and exclusions"]
    Preview -->|Confirmed item IDs| Guard["Validate identity and path"]
    Guard -->|Unchanged and allowed| Bin["Windows Recycle Bin"]
    Guard -->|Changed or protected| Skip["Skip and explain"]
    Bin --> History["Local SQLite history"]
    Skip --> History
```

If Windows cannot recycle a file, the first release will skip it. Permanent deletion is out of scope.

## Roadmap

- [ ] Build a read-only scanner for Windows user temp files
- [ ] Add previews, exclusions and a dry run
- [ ] Test Recycle Bin handling and local history with isolated fixtures
- [ ] Add browser and developer cleanup rules
- [ ] Map disk usage, duplicate files and local AI models
- [ ] Publish a tested Windows installer and user guide

## License

The license for the planned desktop application has yet to be selected.

## Brand assets

The [banner](docs/assets/hcleaner-banner.svg), [square mark](docs/assets/hcleaner-mark.svg) and [badges](docs/assets/hcleaner-badges.svg) live in [docs/assets](docs/assets).

---

<p align="center">
  <img src="docs/assets/hcleaner-mark.svg" alt="HCleaner" width="96" /><br />
  <strong>HCleaner</strong><br />
  See what takes up space. Choose what goes.
</p>
