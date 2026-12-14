# Building HCleaner on Windows 11

## Prerequisites

- Rust stable (`rustup`), MSVC build tools ("Desktop development with C++") and WebView2 (preinstalled on Windows 11)
- Node.js 22 and pnpm 12
- Tauri CLI: `pnpm tauri` (installed as a dev dependency) or `cargo install tauri-cli --version "^2"`

## Core crates and CLI

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -p hcleaner-cli -- --version
cargo run -p hcleaner-cli -- scan --format json   # read-only
```

## Desktop app

```powershell
cd apps\desktop
pnpm install
pnpm tauri dev        # development
pnpm tauri build      # NSIS installer (needs the signing variables below to emit updater artifacts)
```

`apps/desktop/src-tauri` is a separate Cargo workspace (like RUSTAMP Server's desktop app), so `cargo test --workspace` at the repository root does not need WebView2.

## Self-update from GitHub (same approach as RUSTAMP Server)

HCleaner uses `tauri-plugin-updater`. The release workflow publishes a signed installer plus `latest.json` to GitHub Releases; the app checks
`https://github.com/haitruonginfotech/HCleaner/releases/latest/download/latest.json`.

One-time setup (do this yourself; the private key must never be committed):

```powershell
pnpm tauri signer generate -w $HOME\.tauri\hcleaner.key
```

1. Put the printed **public key** into `apps/desktop/src-tauri/tauri.conf.json` -> `plugins.updater.pubkey` (it currently holds a placeholder, so updates report "unavailable").
2. Add repository secrets `TAURI_SIGNING_PRIVATE_KEY` (content of the key file) and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`.
3. Tag a release (`git tag v0.1.0 && git push origin v0.1.0`). The workflow creates a **draft** release; review and publish it manually.

The update check is **off by default** (Settings -> Updates) and is the only network access the app performs.
