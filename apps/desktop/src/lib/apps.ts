import type { AppSize, InstalledApp } from './api';

export type AppSort = 'name' | 'size' | 'date' | 'usage';

export function filterApps(apps: InstalledApp[], query: string): InstalledApp[] {
  const q = query.trim().toLowerCase();
  if (!q) return apps;
  return apps.filter((a) => a.name.toLowerCase().includes(q) || a.publisher.toLowerCase().includes(q));
}

export function sortApps(apps: InstalledApp[], by: AppSort): InstalledApp[] {
  const out = [...apps];
  const byName = (a: InstalledApp, b: InstalledApp) => a.name.localeCompare(b.name, undefined, { sensitivity: 'base' });
  if (by === 'size') out.sort((a, b) => b.sizeBytes - a.sizeBytes || byName(a, b));
  else if (by === 'date') out.sort((a, b) => b.installDate.localeCompare(a.installDate) || byName(a, b));
  else if (by === 'usage') out.sort((a, b) => (b.runCount ?? -1) - (a.runCount ?? -1) || byName(a, b));
  else out.sort(byName);
  return out;
}

/** Fills in measured sizes for programs that reported none; reported sizes are never replaced. */
export function applySizes(apps: InstalledApp[], sizes: AppSize[]): InstalledApp[] {
  const byId = new Map(sizes.map((s) => [s.id, s]));
  return apps.map((a) => {
    const m = byId.get(a.id);
    return m && a.sizeBytes === 0 && m.sizeBytes > 0 ? { ...a, sizeBytes: m.sizeBytes } : a;
  });
}

/** `YYYYMMDD` -> a localized short date; anything else is returned unchanged ('' stays ''). */
export function formatYmd(ymd: string, locale = 'en'): string {
  if (!/^\d{8}$/.test(ymd)) return ymd;
  const d = new Date(Date.UTC(+ymd.slice(0, 4), +ymd.slice(4, 6) - 1, +ymd.slice(6, 8)));
  return new Intl.DateTimeFormat(locale, { dateStyle: 'medium', timeZone: 'UTC' }).format(d);
}

/** Whole days left until `expiresAt` (unix seconds), never negative. */
export function daysLeft(expiresAt: number, nowMs = Date.now()): number {
  return Math.max(0, Math.ceil((expiresAt * 1000 - nowMs) / 86_400_000));
}

const norm = (s: string) => s.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, ' ').trim();

/** Finds the installed program that a package name (e.g. from winget) most likely refers to. */
export function matchInstalled(name: string, apps: InstalledApp[]): InstalledApp | undefined {
  const n = norm(name);
  if (n.length < 3) return undefined;
  const exact = apps.find((a) => norm(a.name) === n);
  if (exact) return exact;
  return apps.find((a) => {
    const m = norm(a.name);
    return m.length >= 4 && (m.startsWith(n + ' ') || n.startsWith(m + ' '));
  });
}
