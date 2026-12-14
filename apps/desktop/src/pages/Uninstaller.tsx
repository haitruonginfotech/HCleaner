import { RefreshCw } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { AppAvatar } from '../components/AppAvatar';
import { Badge, Button, Card, ErrorBanner, Input, Modal, PageHeader, Select } from '../components/ui';
import { api, type InstalledApp, type UninstalledApp } from '../lib/api';
import { toAppError, type AppError } from '../lib/errors';
import { formatBytes, formatDate, formatNumber } from '../lib/format';
import { applySizes, daysLeft, filterApps, formatYmd, sortApps, type AppSort } from '../lib/apps';
import { useErrorText } from '../lib/useError';

export function Uninstaller() {
  const { t, i18n } = useTranslation();
  const locale = i18n.language;
  const errText = useErrorText();
  const [apps, setApps] = useState<InstalledApp[] | null>(null);
  const [error, setError] = useState<AppError | null>(null);
  const [query, setQuery] = useState('');
  const [sort, setSort] = useState<AppSort>('name');
  const [pending, setPending] = useState<InstalledApp | null>(null);
  const [started, setStarted] = useState<string | null>(null);
  const [tab, setTab] = useState<'all' | 'recent'>('all');
  const [measuring, setMeasuring] = useState(false);
  const [icons, setIcons] = useState<Record<string, string>>({});
  const [recent, setRecent] = useState<UninstalledApp[] | null>(null);

  const load = () =>
    api
      .installedApps()
      .then((a) => {
        setApps(a);
        setError(null);
        const ids = a.map((x) => x.id).filter((id) => !(id in icons));
        for (let i = 0; i < ids.length; i += 48) {
          api
            .appIcons(ids.slice(i, i + 48))
            .then((got) => setIcons((cur) => ({ ...cur, ...Object.fromEntries(got.map((g) => [g.id, g.pngBase64])) })))
            .catch(() => undefined);
        }
        if (a.some((x) => x.sizeMeasurable)) {
          setMeasuring(true);
          api
            .measureAppSizes()
            .then((sizes) => setApps((cur) => (cur ? applySizes(cur, sizes) : cur)))
            .catch(() => undefined)
            .finally(() => setMeasuring(false));
        }
      })
      .catch((e) => setError(toAppError(e)));

  const loadRecent = () =>
    api
      .recentlyUninstalled()
      .then(setRecent)
      .catch((e) => setError(toAppError(e)));

  useEffect(() => {
    void load();
    void loadRecent();
    // eslint-disable-next-line react-hooks/exhaustive-deps -- load once on mount
  }, []);

  const shown = useMemo(() => sortApps(filterApps(apps ?? [], query), sort), [apps, query, sort]);

  const confirm = async () => {
    if (!pending) return;
    const app = pending;
    setPending(null);
    try {
      await api.startUninstall(app.id);
      setStarted(app.name);
      setError(null);
      void loadRecent();
    } catch (e) {
      setError(toAppError(e));
    }
  };

  const err = error ? errText(error) : null;

  return (
    <>
      <PageHeader
        title={t('uninstaller.title')}
        subtitle={t('uninstaller.subtitle')}
        actions={
          <Button
            onClick={() => {
              void load();
              void loadRecent();
            }}
          >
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
      {started && (
        <p className="mb-4 rounded-lg bg-primary/10 px-4 py-2 text-sm">{t('uninstaller.started', { name: started })}</p>
      )}
      <div role="tablist" className="mb-4 flex gap-1 border-b border-border">
        {(['all', 'recent'] as const).map((k) => (
          <button
            key={k}
            role="tab"
            aria-selected={tab === k}
            onClick={() => setTab(k)}
            className={`-mb-px border-b-2 px-4 py-2 text-sm font-medium transition-colors ${
              tab === k ? 'border-primary text-primary' : 'border-transparent text-muted hover:text-text'
            }`}
          >
            {t(k === 'all' ? 'uninstaller.tabAll' : 'uninstaller.tabRecent')}
            {k === 'recent' && recent && recent.length > 0 && <span className="ml-1.5 text-xs">({recent.length})</span>}
          </button>
        ))}
      </div>
      {tab === 'all' ? (
        <>
      <div className="mb-3 flex flex-wrap items-center gap-2">
        <Input
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder={t('uninstaller.search')}
          aria-label={t('uninstaller.search')}
          className="w-64"
        />
        <Select value={sort} onChange={(e) => setSort(e.target.value as AppSort)} aria-label={t('uninstaller.sort')}>
          <option value="name">{t('uninstaller.sortName')}</option>
          <option value="size">{t('uninstaller.sortSize')}</option>
          <option value="date">{t('uninstaller.sortDate')}</option>
          <option value="usage">{t('uninstaller.sortUsage')}</option>
        </Select>
        {apps && <span className="text-sm text-muted">{t('uninstaller.count', { count: shown.length })}</span>}
        {measuring && <span className="text-sm text-muted">{t('uninstaller.measuring')}</span>}
      </div>
      {apps && shown.length === 0 && <Card className="text-center text-sm text-muted">{t('uninstaller.empty')}</Card>}
      {shown.length > 0 && (
        <Card>
          <ul className="divide-y divide-border">
            {shown.map((a) => (
              <li key={a.id} className="flex items-center gap-3 py-3 text-sm">
                <AppAvatar name={a.name} icon={icons[a.id]} />
                <div className="min-w-0 flex-1">
                  <p className="font-medium">
                    {a.name} {a.version && <span className="font-normal text-muted">{a.version}</span>}
                  </p>
                  <p className="truncate text-xs text-muted" title={a.location || undefined}>
                    {a.publisher}
                  </p>
                </div>
                {a.scope === 'user' && <Badge>{t('uninstaller.userScope')}</Badge>}
                <span
                  className="w-32 text-right text-xs text-muted"
                  title={a.installDateEstimated ? t('uninstaller.estimated') : undefined}
                >
                  {a.installDate ? `${a.installDateEstimated ? '~' : ''}${formatYmd(a.installDate, locale)}` : '—'}
                </span>
                <span className="w-36 text-right text-xs text-muted">
                  {a.runCount === null ? (
                    t('uninstaller.usageUnknown')
                  ) : (
                    <>
                      {t('uninstaller.runs', { count: a.runCount })}
                      {a.lastUsed && <br />}
                      {a.lastUsed && t('uninstaller.lastUsed', { date: formatYmd(a.lastUsed, locale) })}
                    </>
                  )}
                </span>
                <span className="w-24 text-right tabular-nums text-muted">
                  {a.sizeBytes > 0 ? `${a.sizeMeasurable ? '~' : ''}${formatBytes(a.sizeBytes, locale)}` : '—'}
                </span>
                <Button onClick={() => setPending(a)}>{t('uninstaller.uninstall')}</Button>
              </li>
            ))}
          </ul>
        </Card>
      )}

          <p className="mt-3 text-xs text-muted">{t('uninstaller.sizeEstimateHint')}</p>
          <p className="mt-1 text-xs text-muted">{t('uninstaller.usageHint')}</p>
          <p className="mt-1 text-xs text-muted">{t('uninstaller.cleanNote')}</p>
        </>
      ) : (
        <>
          <p className="mb-3 text-sm text-muted">{t('uninstaller.recentIntro', { days: 30 })}</p>
          {recent && recent.length === 0 && (
            <Card className="text-center text-sm text-muted">{t('uninstaller.recentEmpty', { days: 30 })}</Card>
          )}
          {recent && recent.length > 0 && (
            <Card>
              <ul className="divide-y divide-border">
                {recent.map((r) => (
                  <li key={r.id} className="flex items-center gap-3 py-3 text-sm">
                    <AppAvatar name={r.name} icon={icons[r.id]} />
                    <div className="min-w-0 flex-1">
                      <p className="font-medium">
                        {r.name} {r.version && <span className="font-normal text-muted">{r.version}</span>}
                      </p>
                      <p className="text-xs text-muted">
                        {t('uninstaller.removedOn', { date: formatDate(r.startedAt, locale) })} ·{' '}
                        {t(r.status === 'finished' ? 'uninstaller.statusFinished' : 'uninstaller.statusStill')}
                      </p>
                      <p className="truncate text-xs text-muted">
                        {r.leftoverPath
                          ? t('uninstaller.leftover', { path: r.leftoverPath, size: formatBytes(r.leftoverBytes, locale) })
                          : t('uninstaller.noLeftover')}
                      </p>
                    </div>
                    <Badge tone={r.status === 'finished' ? 'neutral' : 'warning'}>
                      {t('uninstaller.forgottenIn', { count: daysLeft(r.expiresAt) })}
                    </Badge>
                    <Button
                      variant="ghost"
                      onClick={() =>
                        void api
                          .forgetUninstalled(r.id)
                          .then(loadRecent)
                          .catch((e) => setError(toAppError(e)))
                      }
                    >
                      {t('uninstaller.forget')}
                    </Button>
                  </li>
                ))}
              </ul>
            </Card>
          )}
          <p className="mt-3 text-xs text-muted">{t('uninstaller.leftoverNote')}</p>
        </>
      )}
      <Modal
        open={!!pending}
        onOpenChange={(o) => !o && setPending(null)}
        title={t('uninstaller.confirmTitle', { name: pending?.name ?? '' })}
        description={t('uninstaller.confirmBody')}
        footer={
          <>
            <Button variant="ghost" onClick={() => setPending(null)}>
              {t('preview.back')}
            </Button>
            <Button variant="primary" onClick={() => void confirm()}>
              {t('uninstaller.openUninstaller')}
            </Button>
          </>
        }
      >
        <p className="text-sm text-muted">{t('uninstaller.confirmNote', { size: formatNumber(pending?.sizeBytes ?? 0, locale) })}</p>
      </Modal>
    </>
  );
}
