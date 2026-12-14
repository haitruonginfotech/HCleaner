import { describe, expect, it } from 'vitest';
import type { ScanItem } from './api';
import { defaultSelection, pruneSelection, selectionTotals, setAll, toggle } from './selection';

const mk = (id: string, over: Partial<ScanItem> = {}): ScanItem => ({
  id,
  ruleId: 'r',
  category: 'user_temp',
  application: 'Windows',
  path: `C:\\Temp\\${id}`,
  isDir: false,
  logicalBytes: 100,
  sizeOnDisk: 120,
  fileCount: 1,
  modifiedUnix: 0,
  risk: 'SAFE',
  selectedByDefault: true,
  regenerates: true,
  consequence: 'temporary_files',
  ...over,
});

const items = [
  mk('a'),
  mk('b', { logicalBytes: 300, fileCount: 4 }),
  mk('c', { risk: 'REVIEW_REQUIRED', selectedByDefault: false }),
  mk('d', { risk: 'PROTECTED', selectedByDefault: true }),
];

describe('selection', () => {
  it('selects only default-selected, never protected', () => {
    expect([...defaultSelection(items)].sort()).toEqual(['a', 'b']);
  });
  it('never selects review items by default or protected items at all', () => {
    expect(defaultSelection(items).has('c')).toBe(false);
    expect(setAll(items, true).has('d')).toBe(false);
    expect(setAll(items, true).has('c')).toBe(true);
    expect([...setAll(items, true, 'SAFE')].sort()).toEqual(['a', 'b']);
    expect(setAll(items, false).size).toBe(0);
  });
  it('sums totals of the selection', () => {
    const t = selectionTotals(items, new Set(['a', 'b', 'c']));
    expect(t).toEqual({ count: 3, logicalBytes: 500, sizeOnDisk: 360, files: 6, reviewRequired: 1 });
  });
  it('toggles immutably', () => {
    const s = new Set(['a']);
    const n = toggle(s, 'b');
    expect(s.size).toBe(1);
    expect(n.has('b')).toBe(true);
    expect(toggle(n, 'a').has('a')).toBe(false);
  });
  it('prunes ids that disappeared', () => {
    expect([...pruneSelection(items.slice(0, 2), new Set(['a', 'x']))]).toEqual(['a']);
  });
});
