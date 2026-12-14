import { RefreshCw } from 'lucide-react';
import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Link } from 'react-router-dom';
import { Button, Card, CardTitle, ErrorBanner, PageHeader, Progress } from '../components/ui';
import { api, type SpeedUp } from '../lib/api';
import { toAppError, type AppError } from '../lib/errors';
import { formatBytes } from '../lib/format';
import { useErrorText } from '../lib/useError';

export function SpeedUpPage() {
  const { t, i18n } = useTranslation();
  const errText = useErrorText();
  const [data, setData] = useState<SpeedUp | null>(null);
  const [error, setError] = useState<AppError | null>(null);

  const load = () =>
    api
      .speedupReport()
      .then((d) => {
        setData(d);
        setError(null);
      })
      .catch((e) => setError(toAppError(e)));

  useEffect(() => {
    void load();
  }, []);

  const err = error ? errText(error) : null;
  const memPercent = data && data.memoryTotalBytes > 0 ? (data.memoryUsedBytes / data.memoryTotalBytes) * 100 : 0;

  return (
    <>
      <PageHeader
        title={t('speedup.title')}
        subtitle={t('speedup.subtitle')}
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
      {data && (
        <div className="space-y-4">
          <Card>
            <CardTitle>{t('speedup.memory')}</CardTitle>
            <Progress
              value={memPercent}
              tone={memPercent >= 95 ? 'danger' : memPercent >= 85 ? 'warning' : 'primary'}
              label={t('speedup.memoryUsed', {
                used: formatBytes(data.memoryUsedBytes, i18n.language),
                total: formatBytes(data.memoryTotalBytes, i18n.language),
              })}
            />
            <p className="mt-2 text-sm text-muted">{t('speedup.noBoost')}</p>
          </Card>
          <Card>
            <CardTitle>{t('speedup.biggest')}</CardTitle>
            <ul className="divide-y divide-border">
              {data.processes.map((p) => (
                <li key={p.name} className="flex items-center gap-3 py-2 text-sm">
                  <span className="min-w-0 flex-1 truncate">{p.name}</span>
                  {p.count > 1 && <span className="text-muted">×{p.count}</span>}
                  <span className="w-24 text-right tabular-nums">{formatBytes(p.memoryBytes, i18n.language)}</span>
                </li>
              ))}
            </ul>
            <p className="mt-2 text-sm text-muted">{t('speedup.closeYourself')}</p>
          </Card>
          <Card>
            <CardTitle>{t('speedup.ideas')}</CardTitle>
            <ul className="list-disc space-y-1 pl-5 text-sm">
              <li>
                {t('speedup.startupIdea', { count: data.startupEnabled })}{' '}
                <Link className="text-primary underline" to="/startup">
                  {t('nav.startup')}
                </Link>
              </li>
              <li>
                {t('speedup.cleanIdea')}{' '}
                <Link className="text-primary underline" to="/quick-clean">
                  {t('nav.quickClean')}
                </Link>
              </li>
              {data.uptimeDays >= 7 && <li>{t('speedup.restartIdea', { days: data.uptimeDays })}</li>}
            </ul>
          </Card>
        </div>
      )}
    </>
  );
}
