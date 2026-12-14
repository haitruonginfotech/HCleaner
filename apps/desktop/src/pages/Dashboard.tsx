import { Copy, Cpu, History, MemoryStick, ScanSearch, SlidersHorizontal, Sparkles, type LucideIcon } from 'lucide-react';
import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Link } from 'react-router-dom';
import { Mascot } from '../components/Mascot';
import { Button, Card, CardTitle, ErrorBanner } from '../components/ui';
import { api, type DashboardData, type DiskInfo, type LiveUsage } from '../lib/api';
import { cn } from '../lib/cn';
import { toAppError, type AppError } from '../lib/errors';
import { formatBytes, formatDate, percent } from '../lib/format';
import { useErrorText } from '../lib/useError';

function Row({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex justify-between gap-4 py-2 text-sm">
      <dt className="text-muted">{label}</dt>
      <dd className="text-right font-medium">{value}</dd>
    </div>
  );
}

/** Used / free storage as one segmented bar; no decoration beyond the real numbers. */
function StorageBar({ disk, locale }: { disk: DiskInfo; locale: string }) {
  const { t } = useTranslation();
  const used = percent(disk.usedBytes, disk.totalBytes);
  const tone = used > 90 ? 'bg-danger' : used > 75 ? 'bg-warning' : 'bg-primary';
  return (
    <li>
      <div className="mb-1.5 flex flex-wrap items-baseline gap-x-3 gap-y-1">
        <span className="text-[15px] font-semibold">{disk.mountPoint}</span>
        {disk.name && <span className="text-[13px] text-muted">{disk.name}</span>}
        {disk.kind !== 'unknown' && <span className="text-[13px] text-muted">{t(`dashboard.${disk.kind}`)}</span>}
        <span className="num ml-auto text-sm text-text-secondary">
          {t('dashboard.freeOf', { free: formatBytes(disk.availableBytes, locale), total: formatBytes(disk.totalBytes, locale) })}
        </span>
      </div>
      <div
        role="img"
        aria-label={`${disk.mountPoint} ${Math.round(used)}%`}
        className="flex h-3 overflow-hidden rounded-full bg-hover"
      >
        <div className={cn('h-full transition-[width] duration-300', tone)} style={{ width: `${used}%` }} />
      </div>
      <p className="num mt-1 text-xs text-muted">
        {formatBytes(disk.usedBytes, locale)} · {Math.round(used)}%
      </p>
    </li>
  );
}

function QuickAction({ to, icon: Icon, title, desc }: { to: string; icon: LucideIcon; title: string; desc: string }) {
  return (
    <Link
      to={to}
      className="group flex items-center gap-3 rounded-xl border border-border bg-surface p-4 transition-colors duration-150 hover:border-border-strong hover:bg-surface-2"
    >
      <span className="flex size-11 shrink-0 items-center justify-center rounded-lg bg-primary-soft text-primary">
        <Icon className="size-6" aria-hidden />
      </span>
      <span className="min-w-0">
        <span className="block text-[15px] font-semibold">{title}</span>
        <span className="block truncate text-[13px] text-muted">{desc}</span>
      </span>
    </Link>
  );
}

export function Dashboard() {
  const { t, i18n } = useTranslation();
  const errText = useErrorText();
  const [data, setData] = useState<DashboardData | null>(null);
  const [usage, setUsage] = useState<LiveUsage | null>(null);
  const [error, setError] = useState<AppError | null>(null);
  const locale = i18n.language;

  useEffect(() => {
    let alive = true;
    api
      .dashboard()
      .then((d) => alive && setData(d))
      .catch((e) => alive && setError(toAppError(e)));
    return () => {
      alive = false;
    };
  }, []);

  useEffect(() => {
    let alive = true;
    const tick = () => {
      if (document.hidden) return;
      api
        .liveUsage()
        .then((u) => alive && setUsage(u))
        .catch(() => undefined);
    };
    tick();
    const id = window.setInterval(tick, 2000);
    return () => {
      alive = false;
      window.clearInterval(id);
    };
  }, []);

  const sys = data?.system;
  const unknown = t('common.unknown');
  const e = error ? errText(error) : null;

  return (
    <div className="space-y-6">
      {e && <ErrorBanner message={e.message} detail={e.detail} />}

      <section className="flex flex-wrap items-center gap-6 rounded-2xl border border-border bg-primary-soft p-6 shadow-card sm:flex-nowrap sm:p-8">
        <Mascot size={140} className="shrink-0" />
        <div className="min-w-0 flex-1">
          <h2 className="text-[28px] font-bold leading-tight">{t('dashboard.heroTitle')}</h2>
          <p className="mt-1 max-w-xl text-sm text-text-secondary">{t('dashboard.heroBody')}</p>
          <p className="mt-3 text-[13px] text-text-secondary">
            {data?.lastScanUnix ? t('dashboard.lastScanAt', { date: formatDate(data.lastScanUnix, locale) }) : t('dashboard.noScanYet')}
            {data?.estimatedReclaimable && (
              <>
                {' · '}
                <span className="num font-semibold text-primary">{formatBytes(data.estimatedReclaimable.logicalBytes, locale)}</span>{' '}
                {t('dashboard.reclaimableShort')}
              </>
            )}
          </p>
          <div className="mt-5 flex flex-wrap gap-3">
            <Link to="/quick-clean">
              <Button variant="primary" className="h-11 px-6 text-[15px]">
                <ScanSearch className="size-5" aria-hidden />
                {t('dashboard.scanNowShort')}
              </Button>
            </Link>
            <Link to="/custom-clean">
              <Button className="h-11 px-5">
                <SlidersHorizontal className="size-[18px]" aria-hidden />
                {t('dashboard.customize')}
              </Button>
            </Link>
          </div>
        </div>
      </section>

      <section aria-label={t('dashboard.quickActions')} className="grid gap-3 sm:grid-cols-2 xl:grid-cols-4">
        <QuickAction to="/quick-clean" icon={Sparkles} title={t('nav.quickClean')} desc={t('dashboard.qaQuick')} />
        <QuickAction to="/custom-clean" icon={SlidersHorizontal} title={t('nav.customClean')} desc={t('dashboard.qaCustom')} />
        <QuickAction to="/duplicates" icon={Copy} title={t('nav.duplicateFinder')} desc={t('dashboard.qaDup')} />
        <QuickAction to="/history" icon={History} title={t('nav.history')} desc={t('dashboard.qaHistory')} />
      </section>

      {!data && !error && <p className="text-muted">{t('common.loading')}</p>}

      {data && sys && (
        <div className="grid gap-6 xl:grid-cols-[minmax(0,3fr)_minmax(0,2fr)]">
          <Card>
            <CardTitle>{t('dashboard.storage')}</CardTitle>
            {data.disks.length === 0 && <p className="text-sm text-muted">{t('dashboard.noDisks')}</p>}
            <ul className="space-y-5">
              {data.disks.map((d) => (
                <StorageBar key={`${d.mountPoint}-${d.name}`} disk={d} locale={locale} />
              ))}
            </ul>
          </Card>

          <Card>
            <CardTitle>{t('dashboard.system')}</CardTitle>
            <dl className="divide-y divide-border">
              <Row label={t('dashboard.computer')} value={sys.computerName ?? unknown} />
              <Row
                label={t('dashboard.os')}
                value={[sys.osName, sys.osVersion, sys.osBuild && `(${sys.osBuild})`].filter(Boolean).join(' ') || unknown}
              />
              <Row label={t('dashboard.cpu')} value={`${sys.cpuModel ?? unknown} · ${sys.cpuLogicalCores} ${t('common.cores')}`} />
              <Row label={t('dashboard.memory')} value={formatBytes(sys.ramTotalBytes, locale)} />
            </dl>
            <div className="mt-3 flex gap-6 text-sm text-text-secondary">
              <span className="num inline-flex items-center gap-2">
                <Cpu className="size-[18px] text-muted" aria-hidden />
                {usage ? `${Math.round(usage.cpuPercent)}%` : '—'}
              </span>
              <span className="num inline-flex items-center gap-2">
                <MemoryStick className="size-[18px] text-muted" aria-hidden />
                {usage ? `${formatBytes(usage.ramUsedBytes, locale)} / ${formatBytes(usage.ramTotalBytes, locale)}` : '—'}
              </span>
            </div>
          </Card>

          <Card className="xl:col-span-2">
            <CardTitle right={<Link className="text-[13px] text-primary hover:underline" to="/history">{t('nav.history')}</Link>}>
              {t('dashboard.recent')}
            </CardTitle>
            {data.recentCleanups.length === 0 ? (
              <div className="flex items-center gap-4 py-2">
                <Mascot size={56} />
                <p className="text-sm text-muted">{t('dashboard.noRecent')}</p>
              </div>
            ) : (
              <ul className="divide-y divide-border text-sm">
                {data.recentCleanups.map((c) => (
                  <li key={c.id} className="flex items-center justify-between gap-3 py-2.5">
                    <span>{formatDate(c.startedUnix, locale)}</span>
                    {c.dryRun && <span className="text-[13px] text-muted">{t('history.dryRunTag')}</span>}
                    <span className="num ml-auto text-text-secondary">
                      {c.dryRun
                        ? t('history.wouldSummary', { items: c.wouldRecycleItems, size: formatBytes(c.wouldRecycleBytes, locale) })
                        : t('history.summary', { items: c.recycledItems, size: formatBytes(c.recycledBytes, locale) })}
                    </span>
                  </li>
                ))}
              </ul>
            )}
          </Card>
        </div>
      )}
    </div>
  );
}
