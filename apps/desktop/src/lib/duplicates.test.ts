import { describe, expect, it } from 'vitest';
import type { DupGroup } from './api';
import { copySummary, keepFirstInEveryGroup, pruneCopies, toggleCopy, wouldRemoveAll } from './duplicates';

const g = (id: string, size: number, ids: string[]): DupGroup => ({
  id,
  size,
  wastedBytes: size * (ids.length - 1),
  files: ids.map((i) => ({ id: i, path: `C:\\x\\${i}`, modifiedUnix: 0 })),
});
const groups = [g('g1', 100, ['a', 'b', 'c']), g('g2', 50, ['d', 'e'])];

describe('duplicate selection', () => {
  it('keeps the first copy of every group', () => {
    expect([...keepFirstInEveryGroup(groups)].sort()).toEqual(['b', 'c', 'e']);
  });

  it('refuses to select the last remaining copy', () => {
    const sel = new Set(['b', 'c']);
    expect(wouldRemoveAll(groups[0], sel, 'a')).toBe(true);
    expect(toggleCopy(groups, sel, 'a')).toEqual(sel);
    expect(wouldRemoveAll(groups[0], new Set(['b']), 'a')).toBe(false);
  });

  it('toggles copies on and off', () => {
    const on = toggleCopy(groups, new Set(), 'b');
    expect(on.has('b')).toBe(true);
    expect(toggleCopy(groups, on, 'b').has('b')).toBe(false);
  });

  it('repairs a selection that would remove everything and drops unknown ids', () => {
    const fixed = pruneCopies(groups, new Set(['d', 'e', 'zzz']));
    expect(fixed.size).toBe(1);
    expect(fixed.has('zzz')).toBe(false);
  });

  it('sums count and bytes of the selected copies', () => {
    expect(copySummary(groups, new Set(['b', 'c', 'e']))).toEqual({ count: 3, bytes: 250 });
  });
});
