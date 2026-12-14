# Cleanup rules

Rules live in `resources/rules/*.json` (schema version 1). A rule must:

- use `%VAR%\sub\path` roots (never absolute paths, never `..`);
- use the `child_entries` strategy: only direct children of a root are offered;
- set `min_age_days` (items modified more recently are skipped);
- be `SAFE` or `REVIEW_REQUIRED` (`PROTECTED` rules are rejected on load);
- only be `default_selected` when `SAFE`;
- carry a `consequence` key that is translated in both locales.

## Built-in rules (v0.1.0)

| Id | Location | Min age | Risk |
|----|----------|---------|------|
| `win.user_temp` | `%TEMP%` | 7 days | SAFE |
| `win.inet_cache` | `%LOCALAPPDATA%\Microsoft\Windows\INetCache` | 7 days | SAFE |
| `win.d3d_shader_cache` | `%LOCALAPPDATA%\D3DSCache` | 7 days | SAFE |
| `win.thumbnail_cache` | `%LOCALAPPDATA%\Microsoft\Windows\Explorer` (`thumbcache_*.db`, `iconcache_*.db`) | 1 day | SAFE |
| `win.crash_dumps` | `%LOCALAPPDATA%\CrashDumps` (`*.dmp`, `*.mdmp`, `*.hdmp`) | 7 days | REVIEW_REQUIRED |
| `win.wer_reports` | `%LOCALAPPDATA%\Microsoft\Windows\WER\ReportArchive` | 14 days | REVIEW_REQUIRED |

Rules are original work based on Microsoft's documented locations. No rule data was copied from other cleaners.

## Browser cache rules and process blocking

`resources/rules/windows-browsers.json` holds SAFE rules for Edge, Chrome, Brave and Firefox. Roots may contain `*`/`?` in folder-name segments (for example browser profiles); wildcards expand only to real directories, never through symlinks, and every match goes through the same safety checks as a fixed root. Only `Cache`, `Code Cache`, `GPUCache` and `cache2` folders are targeted; passwords, cookies, history and bookmarks are never touched.

A rule can list `blocked_by_processes`. While one of those programs runs, the scanner skips the rule with status `app_running`. `min_age_days: 0` is accepted only for rules that have such a blocker.
