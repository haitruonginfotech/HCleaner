import { useTranslation } from 'react-i18next';
import type { AppError } from './errors';

/** Translates a backend error code; the raw message is kept as small detail text. */
export function useErrorText() {
  const { t, i18n } = useTranslation();
  return (e: AppError) => {
    const key = `errors.${e.code}`;
    return { message: i18n.exists(key) ? t(key) : t('errors.internal'), detail: e.message };
  };
}
