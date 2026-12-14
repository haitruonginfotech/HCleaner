# Changelog

All notable changes are documented here. Format: [Keep a Changelog](https://keepachangelog.com/), versioning: [SemVer](https://semver.org/).

## [Unreleased]

## [1.0.3] - 2026-12-14
- Software Updater: program icons (matched to installed programs by name; a letter tile when none matches).
- Driver Updater rebuilt: a read-only scan lists installed drivers (`Win32_PnPSignedDriver`) and asks Windows Update (`Type='Driver'` search) which updates it offers, then shows three tabs (outdated, up to date, ignored) grouped by category with installed/new version and release date. "Ignore" only stores a driver id in HCleaner's data folder. HCleaner still never downloads or installs a driver: updating opens Windows Update (optional updates) and rolling back opens Device Manager. If Windows Update cannot be reached the lists say so instead of claiming everything is current.
- Driver Updater also searches the Microsoft Update Catalog by hardware id (PCI, USB, HDAUDIO devices of display, audio, network, Bluetooth, camera and USB classes; at most 40 ids per scan, 20 s per request, 120 s overall) and lists a device as outdated when the catalog has a newer Windows 10/11 driver. Virtual and software-only devices are no longer listed.
- Uninstaller: program icons (read from the registry's `DisplayIcon`, validated, extracted read-only and shown as PNG; a letter tile when none).
- Uninstaller: two tabs (all programs; recently uninstalled), an install-date column (falls back to the program folder's creation date, shown with `~`), a usage column (start count and last start from Windows' per-user UserAssist record; "no record" when Windows has none) and measured sizes for programs that report none (read-only, bounded walk of the program folder, shown with `~`). "Recently uninstalled" lists uninstallers started from HCleaner for 30 days with a countdown and a read-only check of whether the program folder is still there; HCleaner holds no program files and removes nothing itself.

## [1.0.0] - 2026-12-14
- UI redesign (first pass): semantic design tokens with checked contrast (deviations from the brief are commented in `styles.css`), grouped sidebar with the approved mascot, header with breadcrumb, CPU/RAM and theme/language menus, full-width content, new Dashboard (hero, storage bars, quick actions, real history) and a three-area Custom Clean (categories, grouped rows, sticky summary / bottom bar). Friendly program names replace executable names in messages. Backend, IPC contracts and safety rules are unchanged.
- Speed Up PC, Optimizer, Software Updater and Driver Updater (advisory only): Speed Up shows memory use and the biggest programs; Optimizer and Driver Updater only open fixed Windows pages (Settings, Device Manager); Software Updater lists `winget upgrade` results and starts `winget upgrade --id` in its own window after confirmation. No RAM boosting, no service changes, no driver downloads.
- Uninstaller: lists installed programs from the Windows Uninstall keys (updates and system components hidden) and starts a program's own uninstaller after confirmation. HCleaner removes nothing itself and never uses quiet uninstall strings.
- Startup Manager: lists Run keys and Startup folders; per-user entries switch on/off through Task Manager's `StartupApproved` values (nothing is deleted); machine entries are read-only.
- Duplicate Finder: pick folders (native dialog owned by the backend, referenced by id), group files by size, 64 KiB prefix hash and full BLAKE3 hash, review sets, keep at least one copy, Recycle Bin only. Kept copies are re-measured right before cleanup.
- Custom Clean page: pick exactly which cleanup rules to scan (backend validates ids; unknown or empty selections are rejected).
- Browser cache rules for Edge, Chrome, Brave and Firefox (`resources/rules/windows-browsers.json`): only cache folders, wildcard profile roots, skipped while the browser is running.
- Rule schema: `blocked_by_processes`; `min_age_days` of 0 is allowed only for rules with a blocking process.

### Added (core, now part of 1.0.0)
- Rust workspace: core types, Windows platform layer, safety engine, rule engine, scanner, cleanup engine, SQLite history, shared application service and a read-only CLI (`hcleaner-cli`).
- Tauri 2 desktop shell with React, TypeScript and Tailwind: Dashboard, Quick Clean (scan, review, exclude, preview, confirm, results), Cleanup History, Exclusions, Settings, About.
- English and Vietnamese interface, dark and light themes, collapsible sidebar.
- Recycle Bin-only cleanup with per-item revalidation, immutable cleanup plans and explicit confirmation.
- Optional self-update from GitHub Releases (signed, disabled until a signing key is configured).
