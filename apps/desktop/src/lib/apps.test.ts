import { describe, expect, it } from 'vitest';
import type { InstalledApp } from './api';
import { applySizes, daysLeft, filterApps, formatYmd, matchInstalled, sortApps } from './apps';

const app = (name: string, sizeBytes: number, installDate: string, publisher = ''): InstalledApp => ({
  id: name,
  name,
  version: '1',
  publisher,
  installDate,
  sizeBytes,
  scope: 'machine',
  installDateEstimated: false,
  location: '',
  sizeMeasurable: false,
  runCount: null,
  lastUsed: null,
});
const list = [app('Zip', 10, '20250101', 'Acme'), app('alpha', 500, '20260101'), app('Beta', 0, '')];

describe('installed apps helpers', () => {
  it('filters by name or publisher, ignoring case', () => {
    expect(filterApps(list, 'ALP').map((a) => a.name)).toEqual(['alpha']);
    expect(filterApps(list, 'acme').map((a) => a.name)).toEqual(['Zip']);
    expect(filterApps(list, '  ')).toHaveLength(3);
  });
  it('sorts by name, size and install date', () => {
    expect(sortApps(list, 'name').map((a) => a.name)).toEqual(['alpha', 'Beta', 'Zip']);
    expect(sortApps(list, 'size').map((a) => a.name)).toEqual(['alpha', 'Zip', 'Beta']);
    expect(sortApps(list, 'date').map((a) => a.name)).toEqual(['alpha', 'Zip', 'Beta']);
  });
  it('sorts by usage with unknown usage last', () => {
    const used = [{ ...app('b', 0, ''), runCount: 2 }, app('a', 0, ''), { ...app('c', 0, ''), runCount: 9 }];
    expect(sortApps(used, 'usage').map((a) => a.name)).toEqual(['c', 'b', 'a']);
  });
  it('fills measured sizes only where none was reported', () => {
    const out = applySizes(list, [
      { id: 'Beta', sizeBytes: 77, complete: true },
      { id: 'Zip', sizeBytes: 999, complete: true },
    ]);
    expect(out.find((a) => a.name === 'Beta')?.sizeBytes).toBe(77);
    expect(out.find((a) => a.name === 'Zip')?.sizeBytes).toBe(10);
  });
  it('matches package names to installed programs', () => {
    const apps = [app('Git', 1, ''), app('Mozilla Firefox (x64 en-US)', 1, ''), app('7-Zip 23.01 (x64)', 1, '')];
    expect(matchInstalled('git', apps)?.name).toBe('Git');
    expect(matchInstalled('Mozilla Firefox', apps)?.name).toBe('Mozilla Firefox (x64 en-US)');
    expect(matchInstalled('7-Zip', apps)?.name).toBe('7-Zip 23.01 (x64)');
    expect(matchInstalled('Zip', apps)).toBeUndefined();
    expect(matchInstalled('xx', apps)).toBeUndefined();
  });
  it('formats install dates and counts remaining days', () => {
    expect(formatYmd('20260131', 'en')).toContain('2026');
    expect(formatYmd('', 'en')).toBe('');
    expect(daysLeft(1000 + 86_400 * 3, 1_000_000)).toBe(3);
    expect(daysLeft(10, 1_000_000)).toBe(0);
  });
});
