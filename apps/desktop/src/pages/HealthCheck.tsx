import { AlertTriangle, CheckCircle2, Info, OctagonAlert, RefreshCw, type LucideIcon } from 'lucide-react';
import { useCallback, useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Link } from 'react-router-dom';
import { Badge, Button, Card, ErrorBanner, PageHeader } from '../components/ui';
import { api, type HealthItem, type HealthReport, type HealthStatus } from '../lib/api';
import { cn } from '../lib/cn';
import { toAppError, type AppError } from '../lib/errors';
import { formatBytes } from '../lib/format';
import { useErrorText } from '../lib/useError';

const ICONS: Record<HealthStatus, LucideIcon> = {
  ok: CheckCircle2,
  info: Info,
  warning: AlertTriangle,
  critical: OctagonAlert,
};
const TONE: Record<HealthStatus, 'success' | 'neutral' | 'warning' | 'danger'> = {
  ok: 'success',
  info: 'neutral',
  warning: 'warning',
  critical: 'danger',
};
const ICON_COLOR: Record<HealthStatus, string> = {
  ok: 'text-success',
  info: 'text-muted',
  warning: 'text-warning',
  critical: 'text-danger',
};

/** Every `health.msg.<id>.<variant>` key the page can ask for; checked by the i18n test. */
export const HEALTH_MESSAGE_VARIANTS: Record<HealthItem['id'], string[]> = {
  disk_space: ['ok', 'warning', 'critical'],
  disk_type: ['info'],
  memory: ['ok', 'warning', 'critical'],
  uptime: ['ok', 'warning'],
  reclaimable: ['info', 'ok', 'warning'],
  last_cleanup: ['ok', 'info', 'never'],
};

function variantFor(c: HealthItem): string {
  if (c.id === 'last_cleanup' && c.days === null) return 'never';
  return c.status;
}

export function HealthCheck() {
  const { t, i18n } = useTranslation();
  const errText = useErrorText();
  const [report, setReport] = useState<HealthReport | null>(null);
  const [error, setError] = useState<AppError | null>(null);
  const [loading, setLoading] = useState(true);
  const locale = i18n.language;

  const run = useCallback(() => {
    setLoading(true);
    api
      .healthCheck()
      .then((r) => {
        setReport(r);
        setError(null);
      })
      .catch((e) => setError(toAppError(e)))
      .finally(() => setLoading(false));
  }, []);

  useEffect(run, [run]);

  const message = (c: HealthItem) =>
    t(`health.msg.${c.id}.${variantFor(c)}`, {
      drive: c.drive ?? '',
      free: formatBytes(c.bytes ?? 0, locale),
      used: formatBytes(c.bytes ?? 0, locale),
      size: formatBytes(c.bytes ?? 0, locale),
      total: formatBytes(c.bytesTotal ?? 0, locale),
      percent: Math.round(c.percent ?? 0),
      days: c.days ?? 0,
    });

  const score = report?.score ?? 0;
  const scoreTone = score >= 85 ? 'text-success' : score >= 60 ? 'text-warning' : 'text-danger';
  const scoreLabel = score >= 85 ? t('health.scoreGood') : score >= 60 ? t('health.scoreFair') : t('health.scorePoor');
  const e = error ? errText(error) : null;

  return (
    <div>
      <PageHeader
        title={t('health.title')}
        subtitle={t('health.subtitle')}
        actions={
          <Button onClick={run} loading={loading}>
            <RefreshCw className="size-4" aria-hidden />
            {t('health.refresh')}
          </Button>
        }
      />
      {e && <ErrorBanner message={e.message} detail={e.detail} onClose={() => setError(null)} />}

      {report && (
        <>
          <Card className="mb-4 flex items-center gap-6">
            <div className="text-center">
              <div className={cn('text-5xl font-semibold tabular-nums', scoreTone)} aria-label={`${t('health.score')} ${score}`}>
                {score}
              </div>
              <div className="text-xs text-muted">/ 100</div>
            </div>
            <div>
              <div className="text-sm text-muted">{t('health.score')}</div>
              <div className={cn('text-lg font-semibold', scoreTone)}>{scoreLabel}</div>
              <p className="mt-1 text-xs text-muted">{t('health.scoreHint')}</p>
              <p className="mt-1 text-xs text-muted">
                {t('health.checkedAt', { time: new Date(report.generatedUnix * 1000).toLocaleTimeString(locale) })}
              </p>
            </div>
          </Card>

          <ul className="space-y-3">
            {report.checks.map((c) => {
              const Icon = ICONS[c.status];
              return (
                <li key={c.id}>
                  <Card className="flex items-start gap-4">
                    <Icon className={cn('mt-0.5 size-5 shrink-0', ICON_COLOR[c.status])} aria-hidden />
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-2">
                        <h2 className="text-sm font-semibold">{t(`health.name.${c.id}`)}</h2>
                        <Badge tone={TONE[c.status]}>{t(`health.status.${c.status}`)}</Badge>
                      </div>
                      <p className="mt-1 text-sm text-muted">{message(c)}</p>
                      {c.action === 'restart' && <p className="mt-1 text-xs text-muted">{t('health.restartHint')}</p>}
                    </div>
                    {c.action === 'quick_clean' && (
                      <Link to="/quick-clean" className="shrink-0 text-sm font-medium text-primary hover:underline">
                        {t('health.goQuickClean')}
                      </Link>
                    )}
                  </Card>
                </li>
              );
            })}
          </ul>
        </>
      )}
    </div>
  );
}
