import type { DriverItem } from './api';

export function groupByCategory(items: DriverItem[]): [string, DriverItem[]][] {
  const map = new Map<string, DriverItem[]>();
  for (const i of items) map.set(i.category, [...(map.get(i.category) ?? []), i]);
  return [...map.entries()].sort(([a], [b]) => a.localeCompare(b));
}
