import i18n from 'i18next';
import { initReactI18next } from 'react-i18next';
import en from './en.json';
import vi from './vi.json';

export type Lang = 'en' | 'vi';
export const LANGUAGES: Lang[] = ['en', 'vi'];

/** Resolves the `system` language setting from the browser/OS locale. */
export function resolveLanguage(setting: string, navigatorLanguage?: string): Lang {
  if (setting === 'en' || setting === 'vi') return setting;
  const nav = (navigatorLanguage ?? (typeof navigator !== 'undefined' ? navigator.language : 'en')).toLowerCase();
  return nav.startsWith('vi') ? 'vi' : 'en';
}

void i18n.use(initReactI18next).init({
  resources: { en: { translation: en }, vi: { translation: vi } },
  lng: resolveLanguage('system'),
  fallbackLng: 'en',
  interpolation: { escapeValue: false },
  returnNull: false,
});

export default i18n;
