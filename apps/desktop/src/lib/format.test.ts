import { describe, expect, it } from 'vitest';
import { baseName, formatBytes, formatDuration, percent } from './format';
import { toAppError } from './errors';

describe('formatBytes', () => {
  it('uses binary units', () => {
    expect(formatBytes(0)).toBe('0 B');
    expect(formatBytes(1023)).toBe('1023 B');
    expect(formatBytes(1024)).toBe('1.00 KB');
    expect(formatBytes(1536)).toBe('1.50 KB');
    expect(formatBytes(5 * 1024 ** 3)).toBe('5.00 GB');
  });
  it('rejects nonsense', () => {
    expect(formatBytes(-1)).toBe('—');
    expect(formatBytes(Number.NaN)).toBe('—');
  });
  it('scales precision with size', () => {
    expect(formatBytes(150 * 1024 * 1024)).toBe('150 MB');
    expect(formatBytes(15 * 1024 * 1024)).toBe('15.0 MB');
  });
});

describe('helpers', () => {
  it('formats durations', () => {
    expect(formatDuration(250)).toBe('250 ms');
    expect(formatDuration(2500)).toBe('2.5 s');
    expect(formatDuration(125_000)).toBe('2 min 5 s');
  });
  it('clamps percentages', () => {
    expect(percent(50, 200)).toBe(25);
    expect(percent(5, 0)).toBe(0);
    expect(percent(500, 100)).toBe(100);
  });
  it('takes the last path segment', () => {
    expect(baseName('C:\\Users\\x\\AppData\\Local\\Temp\\foo.tmp')).toBe('foo.tmp');
    expect(baseName('/tmp/a/')).toBe('a');
  });
});

describe('toAppError', () => {
  it('keeps backend errors', () => {
    expect(toAppError({ code: 'busy', message: 'x' })).toEqual({ code: 'busy', message: 'x' });
  });
  it('wraps strings and unknowns', () => {
    expect(toAppError('boom').code).toBe('internal');
    expect(toAppError(new Error('e')).message).toBe('e');
    expect(toAppError(42).code).toBe('internal');
  });
});
