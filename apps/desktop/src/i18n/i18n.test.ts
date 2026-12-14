import { describe, expect, it } from 'vitest';
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import en from './en.json';
import vi from './vi.json';
import { resolveLanguage } from './index';
import { HEALTH_MESSAGE_VARIANTS } from '../pages/HealthCheck';

type Tree = { [k: string]: string | Tree };

function flatten(tree: Tree, prefix = ''): Record<string, string> {
  const out: Record<string, string> = {};
  for (const [k, v] of Object.entries(tree)) {
    const key = prefix ? `${prefix}.${k}` : k;
    if (typeof v === 'string') out[key] = v;
    else Object.assign(out, flatten(v, key));
  }
  return out;
}

const E = flatten(en as Tree);
const V = flatten(vi as Tree);

function sources(dir: string): string[] {
  return readdirSync(dir).flatMap((n) => {
    const p = join(dir, n);
    if (statSync(p).isDirectory()) return n === 'i18n' ? [] : sources(p);
    return /\.(ts|tsx)$/.test(n) && !/\.test\./.test(n) ? [p] : [];
  });
}

const REPO = fileURLToPath(new URL('../../../../', import.meta.url));

describe('dynamic key families', () => {
  const need = (keys: string[]) => keys.filter((k) => !(k in E));
  it('covers every rule id and consequence in the shipped rule file', () => {
    const ruleDir = join(REPO, 'resources/rules');
    const rules = readdirSync(ruleDir)
      .filter((n) => n.endsWith('.json'))
      .flatMap((n) => (JSON.parse(readFileSync(join(ruleDir, n), 'utf8')) as { rules: { id: string; consequence: string; category: string }[] }).rules);
    const keys = rules.flatMap((r) => [`rules.${r.id}`, `consequence.${r.consequence}`, `category.${r.category}`]);
    expect(need([...keys, 'rules.dup.files', 'consequence.duplicate_file'])).toEqual([]);
  });
  it('covers the shortcut cards', () => {
    const prefixes = ['optimizer.power', 'optimizer.storage', 'optimizer.startupApps', 'optimizer.background', 'drivers.optional', 'drivers.windowsUpdate', 'drivers.deviceManager'];
    expect(need(prefixes.flatMap((p) => [`${p}.title`, `${p}.desc`]))).toEqual([]);
  });

  it('covers startup sources', () => {
    expect(need(['run_user', 'run_machine', 'folder_user', 'folder_common'].map((c) => `startup.source_${c}`))).toEqual([]);
  });
  it('covers every Health Check name, status and message', () => {
    const keys = [
      ...['ok', 'info', 'warning', 'critical'].map((c) => `health.status.${c}`),
      ...Object.keys(HEALTH_MESSAGE_VARIANTS).map((id) => `health.name.${id}`),
      ...Object.entries(HEALTH_MESSAGE_VARIANTS).flatMap(([id, vs]) => vs.map((v) => `health.msg.${id}.${v}`)),
    ];
    expect(need(keys)).toEqual([]);
  });
  it('covers backend reject, warning, status, risk and outcome codes', () => {
    const keys = [
      ...['not_found', 'path_changed', 'parent_replaced', 'outside_approved_roots', 'is_approved_root', 'protected', 'excluded', 'reparse_point', 'cloud_placeholder', 'identity_changed', 'structure_changed', 'risk_protected', 'recycle_bin_unavailable', 'io_error'].map((c) => `reject.${c}`),
      ...['root_is_link_or_not_a_directory', 'root_is_protected', 'root_unreadable'].map((c) => `warning.${c}`),
      ...['scanned', 'unsupported_os', 'not_detected', 'root_missing', 'root_rejected', 'app_running'].map((c) => `ruleStatus.${c}`),
      ...['SAFE', 'REVIEW_REQUIRED', 'PROTECTED', 'SAFE_hint', 'REVIEW_REQUIRED_hint'].map((c) => `risk.${c}`),
      ...['recycled', 'would_recycle', 'skipped', 'failed', 'cancelled'].map((c) => `run.outcome_${c}`),
      ...['busy', 'no_scan', 'empty_selection', 'unknown_item', 'unknown_plan', 'token_mismatch', 'protected_item', 'invalid_path', 'invalid_settings', 'database', 'io', 'internal', 'unknown_rule', 'keeps_no_copy', 'keeper_changed', 'protected_folder', 'not_a_folder', 'unknown_folder', 'startup_read_only', 'winget_missing'].map((c) => `errors.${c}`),
      ...['user_temp', 'app_cache', 'browser_cache', 'thumbnail_cache', 'logs', 'install_leftovers', 'crash_dumps', 'developer_cache', 'duplicates'].map((c) => `category.${c}`),
      ...['too_new', 'excluded', 'reparse_point', 'cloud_placeholder', 'protected', 'too_small', 'unreadable_entries'].map((c) => `clean.skipped_${c}`),
    ];
    expect(need(keys)).toEqual([]);
  });
});

describe('locales', () => {
  it('English and Vietnamese have exactly the same keys', () => {
    expect(Object.keys(V).sort()).toEqual(Object.keys(E).sort());
  });
  it('has no empty strings', () => {
    for (const [k, v] of [...Object.entries(E), ...Object.entries(V)]) expect(v.trim(), k).not.toBe('');
  });
  it('uses the same {{placeholders}} in both languages', () => {
    const ph = (s: string) => (s.match(/\{\{\w+\}\}/g) ?? []).sort().join(',');
    for (const k of Object.keys(E)) expect(ph(V[k]), k).toBe(ph(E[k]));
  });
  it('defines every literal key used in the source code', () => {
    const missing: string[] = [];
    for (const f of sources(fileURLToPath(new URL('..', import.meta.url)))) {
      const text = readFileSync(f, 'utf8');
      for (const m of text.matchAll(/\bt\(\s*['"`]([\w.-]+)['"`]/g)) {
        if (!(m[1] in E)) missing.push(`${f.split('src')[1]}: ${m[1]}`);
      }
    }
    expect(missing).toEqual([]);
  });
  it('resolves the system language', () => {
    expect(resolveLanguage('system', 'vi-VN')).toBe('vi');
    expect(resolveLanguage('system', 'en-US')).toBe('en');
    expect(resolveLanguage('system', 'fr-FR')).toBe('en');
    expect(resolveLanguage('vi', 'en-US')).toBe('vi');
  });
});
