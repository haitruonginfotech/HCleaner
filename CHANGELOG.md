# Changelog

All notable changes are documented here. Format: [Keep a Changelog](https://keepachangelog.com/), versioning: [SemVer](https://semver.org/).

## [Unreleased]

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
