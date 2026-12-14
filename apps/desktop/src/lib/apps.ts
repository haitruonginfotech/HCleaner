import type { InstalledApp } from './api';

export type AppSort = 'name' | 'size' | 'date';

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
  else out.sort(byName);
  return out;
}
