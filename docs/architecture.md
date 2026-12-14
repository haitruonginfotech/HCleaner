# Architecture

```
apps/desktop      Tauri 2 shell (src-tauri) + React/TypeScript UI (src)
apps/cli          hcleaner-cli: read-only command line
crates/
  hcleaner-core       shared types: ScanItem, RiskLevel, Fingerprint, CancelToken
  hcleaner-platform   Windows paths (%VAR% resolver), file metadata, system/disk info, shell helpers
  hcleaner-safety     protected-path policy, exclusions, tree measuring, item revalidation
  hcleaner-rules      declarative cleanup rules (JSON) + validation
  hcleaner-scanner    read-only, parallel, cancellable scan
  hcleaner-cleaner    immutable cleanup plans, confirmation token, Recycle Bin execution
  hcleaner-database   SQLite: settings, exclusions, scan and cleanup history
  hcleaner-service    AppService: the only API used by the desktop app and the CLI
resources/rules       built-in rule files
```

## Data flow

1. **Scan** (`start_scan`): rules -> resolved roots -> direct children of each root are measured in parallel. The result is a list of `ScanItem` with backend-generated ids and a fingerprint (size, file count, newest timestamp, identity).
2. **Preview** (`preview_cleanup(ids)`): the selected ids are resolved against the held scan. Nested items are dropped, protected items rejected, totals computed and a blake3 hash produced. The plan is immutable.
3. **Confirm** (`execute_cleanup(planId, token)`): the token must equal the plan hash.
4. **Execute**: items run one at a time. Before each item the safety layer re-checks risk, metadata, canonical path, approved root, protected paths, current exclusions and the fingerprint. Only then is the item handed to the Recycle Bin. Failures are reported per item; there is no fallback deletion.
5. **History**: a session row plus per-item rows in SQLite (profile folder redacted to `%USERPROFILE%`).

## Why a shared service

The UI and the CLI go through the same `AppService`, so there is exactly one implementation of every safety check. Tauri commands are thin wrappers.

## Updates

`tauri-plugin-updater` is registered at runtime. If the signing public key is a placeholder the plugin simply fails to register and the UI shows "updates unavailable". See `docs/build-windows.md`.
