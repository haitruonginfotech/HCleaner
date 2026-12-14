import type { DupGroup } from './api';

/**
 * Selection helpers for the duplicate finder. The backend also refuses a plan that removes
 * every copy; these helpers make the UI never offer it in the first place.
 */

/** Ticks every copy except the first (the backend lists the oldest copy first). */
export function keepFirstInEveryGroup(groups: DupGroup[]): Set<string> {
  const out = new Set<string>();
  for (const g of groups) for (const f of g.files.slice(1)) out.add(f.id);
  return out;
}

/** Whether ticking `fileId` would leave the group without a kept copy. */
export function wouldRemoveAll(group: DupGroup, selected: Set<string>, fileId: string): boolean {
  if (selected.has(fileId)) return false;
  return group.files.every((f) => f.id === fileId || selected.has(f.id));
}

export function toggleCopy(groups: DupGroup[], selected: Set<string>, fileId: string): Set<string> {
  const group = groups.find((g) => g.files.some((f) => f.id === fileId));
  if (!group) return selected;
  const next = new Set(selected);
  if (next.has(fileId)) next.delete(fileId);
  else if (!wouldRemoveAll(group, selected, fileId)) next.add(fileId);
  return next;
}

/** Drops ids that no longer exist and repairs groups that would lose every copy. */
export function pruneCopies(groups: DupGroup[], selected: Set<string>): Set<string> {
  const next = new Set<string>();
  for (const g of groups) {
    const chosen = g.files.filter((f) => selected.has(f.id));
    const keep = chosen.length >= g.files.length ? chosen.slice(1) : chosen;
    for (const f of keep) next.add(f.id);
  }
  return next;
}

export function copySummary(groups: DupGroup[], selected: Set<string>): { count: number; bytes: number } {
  let count = 0;
  let bytes = 0;
  for (const g of groups)
    for (const f of g.files)
      if (selected.has(f.id)) {
        count += 1;
        bytes += g.size;
      }
  return { count, bytes };
}
