import { RefreshCw } from 'lucide-react';
import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Badge, Button, Card, ErrorBanner, PageHeader, Switch } from '../components/ui';
import { api, type StartupEntry } from '../lib/api';
import { toAppError, type AppError } from '../lib/errors';
import { useErrorText } from '../lib/useError';

export function Startup() {
  const { t } = useTranslation();
  const errText = useErrorText();
  const [entries, setEntries] = useState<StartupEntry[] | null>(null);
  const [error, setError] = useState<AppError | null>(null);
  const [busy, setBusy] = useState<string | null>(null);

  const load = () =>
    api
      .startupEntries()
      .then((e) => {
        setEntries(e);
        setError(null);
      })
      .catch((e) => setError(toAppError(e)));

  useEffect(() => {
    void load();
  }, []);

  const toggle = async (id: string, enabled: boolean) => {
    setBusy(id);
    try {
      setEntries(await api.setStartupEnabled(id, enabled));
      setError(null);
    } catch (e) {
      setError(toAppError(e));
    } finally {
      setBusy(null);
    }
  };

  const err = error ? errText(error) : null;
  const enabledCount = entries?.filter((e) => e.enabled).length ?? 0;

  return (
    <>
      <PageHeader
        title={t('startup.title')}
        subtitle={t('startup.subtitle')}
        actions={
          <Button onClick={() => void load()}>
            <RefreshCw className="size-4" aria-hidden />
            {t('health.refresh')}
          </Button>
        }
      />
      {err && (
        <div className="mb-4">
          <ErrorBanner message={err.message} detail={err.detail} onClose={() => setError(null)} />
        </div>
      )}
      {entries && entries.length === 0 && <Card className="text-center text-sm text-muted">{t('startup.empty')}</Card>}
      {entries && entries.length > 0 && (
        <>
          <p className="mb-3 text-sm text-muted">{t('startup.summary', { enabled: enabledCount, total: entries.length })}</p>
          <Card>
            <ul className="divide-y divide-border">
              {entries.map((e) => (
                <li key={e.id} className="flex items-center gap-3 py-3 text-sm">
                  <Switch
                    checked={e.enabled}
                    disabled={!e.canToggle || busy === e.id}
                    onCheckedChange={(v) => void toggle(e.id, v)}
                    label={t('startup.toggle', { name: e.name })}
                  />
                  <div className="min-w-0 flex-1">
                    <p className="font-medium">{e.name}</p>
                    <p className="truncate text-xs text-muted" title={e.command}>
                      {e.command}
                    </p>
                  </div>
                  <Badge>{t(`startup.source_${e.source}`)}</Badge>
                  {!e.canToggle && <Badge tone="warning">{t('startup.readOnly')}</Badge>}
                </li>
              ))}
            </ul>
          </Card>
          <p className="mt-3 text-xs text-muted">{t('startup.note')}</p>
        </>
      )}
    </>
  );
}
