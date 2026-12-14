import { describe, expect, it } from 'vitest';
import { friendlyApp, friendlyApps } from './appNames';

describe('friendly program names', () => {
  it('maps browsers and keeps unknown programs', () => {
    expect(friendlyApp('msedge.exe')).toBe('Microsoft Edge');
    expect(friendlyApp('CHROME.EXE')).toBe('Google Chrome');
    expect(friendlyApp('foo.exe')).toBe('foo.exe');
  });
  it('lists each program once', () => {
    expect(friendlyApps(['brave.exe', 'brave.exe', 'firefox.exe'])).toBe('Brave, Mozilla Firefox');
  });
});
