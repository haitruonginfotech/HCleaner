# Contributing

## Ground rules

1. Safety first: nothing may delete permanently, accept arbitrary paths from the UI, or skip revalidation. New cleanup rules must follow `docs/cleanup-rules.md`.
2. Tests that touch the file system use synthetic fixtures in temp directories and the mock Recycle Bin. **Never** run a real cleanup on your own machine from tests.
3. Code, comments, commits and docs are in English. UI strings go through i18n (EN and VI, see `docs/localization.md`).
4. Do not copy code, rules or assets from other cleaners. Kleaner in particular is proprietary: ideas only.

## Workflow

```powershell
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cd apps/desktop
pnpm install
pnpm lint; pnpm typecheck; pnpm test
```

Use Conventional Commits (`feat:`, `fix:`, `docs:`, `test:`, `refactor:`, `chore:`).
