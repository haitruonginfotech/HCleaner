import { create } from 'zustand';
import { api, type Settings } from '../lib/api';
import i18n, { resolveLanguage } from '../i18n';
import { toAppError, type AppError } from '../lib/errors';

export const DEFAULT_SETTINGS: Settings = {
  language: 'system',
  theme: 'system',
  performanceProfile: 'balanced',
  minFileAgeDays: 0,
  minFileSizeBytes: 0,
  dryRunByDefault: false,
  historyRetentionDays: 90,
  checkUpdatesOnStart: false,
  sidebarCollapsed: false,
};

/** Applies the `dark` class and the UI language. Safe to call repeatedly. */
export function applyAppearance(s: Pick<Settings, 'theme' | 'language'>): void {
  const prefersDark = window.matchMedia('(prefers-color-scheme: dark)').matches;
  const dark = s.theme === 'dark' || (s.theme === 'system' && prefersDark);
  document.documentElement.classList.toggle('dark', dark);
  const lang = resolveLanguage(s.language);
  document.documentElement.lang = lang;
  if (i18n.language !== lang) void i18n.changeLanguage(lang);
}

interface SettingsState {
  settings: Settings;
  loaded: boolean;
  error: AppError | null;
  load: () => Promise<void>;
  update: (patch: Partial<Settings>) => Promise<void>;
  reset: () => Promise<void>;
}

export const useSettings = create<SettingsState>((set, get) => ({
  settings: DEFAULT_SETTINGS,
  loaded: false,
  error: null,
  load: async () => {
    try {
      const s = await api.getSettings();
      set({ settings: s, loaded: true, error: null });
      applyAppearance(s);
    } catch (e) {
      set({ loaded: true, error: toAppError(e) });
      applyAppearance(DEFAULT_SETTINGS);
    }
  },
  update: async (patch) => {
    const next = { ...get().settings, ...patch };
    set({ settings: next }); // optimistic: the UI reacts immediately
    applyAppearance(next);
    try {
      const saved = await api.saveSettings(next);
      set({ settings: saved, error: null });
    } catch (e) {
      const prev = await api.getSettings().catch(() => DEFAULT_SETTINGS);
      set({ settings: prev, error: toAppError(e) });
      applyAppearance(prev);
    }
  },
  reset: async () => {
    try {
      const s = await api.resetSettings();
      set({ settings: s, error: null });
      applyAppearance(s);
    } catch (e) {
      set({ error: toAppError(e) });
    }
  },
}));
