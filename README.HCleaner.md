# HCleaner

Advanced system cleaner and storage manager for Windows 11, by **HAI TRUONG IT**.
Rust + Tauri 2 + React/TypeScript. Local-first, no telemetry, no account.

> This file is named `README.HCleaner.md` because the repository's existing `README.md` (a Shopify theme note) was left untouched. Rename it to `README.md` when you are ready.

## Version 1.0.0

- Read-only scan of well-known temporary and cache locations, with live progress and cancel
- Review, exclude, preview and explicit confirmation
- Items go to the **Windows Recycle Bin** only; each item is rechecked right before it moves
- Cleanup history, exclusions, English/Vietnamese UI, dark/light themes
- Optional update check against GitHub Releases (off by default)
- `hcleaner-cli`: read-only scan and history

## Safety

See [docs/safety-policy.md](docs/safety-policy.md). No registry cleaning, no RAM boosting, no automatic driver or service changes.

## Build

See [docs/build-windows.md](docs/build-windows.md) and [docs/architecture.md](docs/architecture.md).

## License

No license has been selected yet; all rights reserved until one is chosen.
