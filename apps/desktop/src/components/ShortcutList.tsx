import { ExternalLink } from 'lucide-react';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { api } from '../lib/api';
import { toAppError, type AppError } from '../lib/errors';
import { useErrorText } from '../lib/useError';
import { Button, Card, ErrorBanner } from './ui';

export interface Shortcut {
  /** Backend code of the Windows page; the backend only opens a fixed list of pages. */
  code: string;
  /** i18n prefix: `<prefix>.title` and `<prefix>.desc`. */
  prefix: string;
}

/** Cards that explain one thing and open the matching Windows page. HCleaner changes nothing. */
export function ShortcutList({ items }: { items: Shortcut[] }) {
  const { t } = useTranslation();
  const errText = useErrorText();
  const [error, setError] = useState<AppError | null>(null);
  const err = error ? errText(error) : null;

  const open = (code: string) =>
    api
      .openWindowsPage(code)
      .then(() => setError(null))
      .catch((e) => setError(toAppError(e)));

  return (
    <>
      {err && (
        <div className="mb-4">
          <ErrorBanner message={err.message} detail={err.detail} onClose={() => setError(null)} />
        </div>
      )}
      <div className="space-y-3">
        {items.map((s) => (
          <Card key={s.code}>
            <div className="flex items-center gap-4">
              <div className="min-w-0 flex-1">
                <p className="font-medium">{t(`${s.prefix}.title`)}</p>
                <p className="text-sm text-muted">{t(`${s.prefix}.desc`)}</p>
              </div>
              <Button onClick={() => void open(s.code)}>
                <ExternalLink className="size-4" aria-hidden />
                {t('tools.open')}
              </Button>
            </div>
          </Card>
        ))}
      </div>
    </>
  );
}
