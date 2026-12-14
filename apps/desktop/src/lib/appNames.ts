const NAMES: Record<string, string> = {
  'msedge.exe': 'Microsoft Edge',
  'chrome.exe': 'Google Chrome',
  'brave.exe': 'Brave',
  'firefox.exe': 'Mozilla Firefox',
};

/** User-facing program name for an executable; unknown programs keep their file name. */
export function friendlyApp(exe: string): string {
  return NAMES[exe.toLowerCase()] ?? exe;
}

export function friendlyApps(exes: string[]): string {
  return [...new Set(exes.map(friendlyApp))].join(', ');
}
