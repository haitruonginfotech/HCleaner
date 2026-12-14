import type { Risk, ScanItem } from './api';

export interface Totals {
  count: number;
  logicalBytes: number;
  sizeOnDisk: number;
  files: number;
  reviewRequired: number;
}

/** Items the backend marked as selected by default (SAFE only, by backend rule). */
export function defaultSelection(items: ScanItem[]): Set<string> {
  return new Set(items.filter((i) => i.selectedByDefault && i.risk !== 'PROTECTED').map((i) => i.id));
}

export function selectionTotals(items: ScanItem[], selected: Set<string>): Totals {
  const t: Totals = { count: 0, logicalBytes: 0, sizeOnDisk: 0, files: 0, reviewRequired: 0 };
  for (const i of items) {
    if (!selected.has(i.id)) continue;
    t.count += 1;
    t.logicalBytes += i.logicalBytes;
    t.sizeOnDisk += i.sizeOnDisk;
    t.files += i.fileCount;
    if (i.risk === 'REVIEW_REQUIRED') t.reviewRequired += 1;
  }
  return t;
}

/** Drops ids that no longer exist (after cleanup or an exclusion). */
export function pruneSelection(items: ScanItem[], selected: Set<string>): Set<string> {
  const alive = new Set(items.map((i) => i.id));
  return new Set([...selected].filter((id) => alive.has(id)));
}

export function setAll(items: ScanItem[], on: boolean, risk?: Risk): Set<string> {
  return new Set(
    on ? items.filter((i) => i.risk !== 'PROTECTED' && (!risk || i.risk === risk)).map((i) => i.id) : [],
  );
}

export function toggle(selected: Set<string>, id: string): Set<string> {
  const next = new Set(selected);
  if (next.has(id)) next.delete(id);
  else next.add(id);
  return next;
}
