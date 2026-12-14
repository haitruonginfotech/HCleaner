import { describe, expect, it } from 'vitest';
import type { InstalledApp } from './api';
import { filterApps, sortApps } from './apps';

const app = (name: string, sizeBytes: number, installDate: string, publisher = ''): InstalledApp => ({
  id: name,
  name,
  version: '1',
  publisher,
  installDate,
  sizeBytes,
  scope: 'machine',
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
});
