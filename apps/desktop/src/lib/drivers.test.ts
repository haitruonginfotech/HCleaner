import { describe, expect, it } from 'vitest';
import type { DriverItem } from './api';
import { groupByCategory } from './drivers';

const d = (id: string, category: string): DriverItem => ({
  id,
  name: id,
  category,
  manufacturer: '',
  installedVersion: '',
  installedDate: '',
  newVersion: '',
  newDate: '',
});

describe('driver grouping', () => {
  it('groups by category in a stable order', () => {
    const g = groupByCategory([d('1', 'network'), d('2', 'audio'), d('3', 'network')]);
    expect(g.map(([c, l]) => [c, l.length])).toEqual([
      ['audio', 1],
      ['network', 2],
    ]);
  });
});
