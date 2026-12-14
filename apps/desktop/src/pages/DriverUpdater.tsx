import {
  Bluetooth,
  Camera,
  ChevronDown,
  ChevronUp,
  Cpu,
  Globe,
  HardDrive,
  Keyboard,
  MoreHorizontal,
  Monitor,
  Music,
  Printer,
  Settings2,
  Usb,
  type LucideIcon,
} from 'lucide-react';
import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Mascot } from '../components/Mascot';
import { Menu } from '../components/ui/Menu';
import { Button, Card, ErrorBanner, IndeterminateBar, PageHeader } from '../components/ui';
import { api, type DriverScan } from '../lib/api';
import { toAppError, type AppError } from '../lib/errors';
import { formatYmd } from '../lib/apps';
import { groupByCategory } from '../lib/drivers';
import { useErrorText } from '../lib/useError';

const ICONS: Record<string, LucideIcon> = {
  audio: Music,
  bluetooth: Bluetooth,
  network: Globe,
  display: Monitor,
  usb: Usb,
  input: Keyboard,
  storage: HardDrive,
  processor: Cpu,
  camera: Camera,
  printer: Printer,
  system: Settings2,
  other: Settings2,
};

type Tab = 'outdated' | 'current' | 'ignored';

export function DriverUpdater() {
  const { t, i18n } = useTranslation();
  const locale = i18n.language;
  const errText = useErrorText();
  const [scan, setScan] = useState<DriverScan | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<AppError | null>(null);
  const [tab, setTab] = useState<Tab>('outdated');
  const [closed, setClosed] = useState<Record<string, boolean>>({});

  const run = async () => {
    setBusy(true);
    try {
      setScan(await api.scanDrivers());
      setError(null);
    } catch (e) {
      setError(toAppError(e));
    } finally {
      setBusy(false);
    }
  };

  const open = (code: string) => api.openWindowsPage(code).catch((e) => setError(toAppError(e)));
  const toggleIgnore = (id: string, ignore: boolean) =>
    (ignore ? api.ignoreDriver(id) : api.unignoreDriver(id)).then(run).catch((e) => setError(toAppError(e)));

  const items = useMemo(() => (scan ? scan[tab] : []), [scan, tab]);
  const groups = useMemo(() => groupByCategory(items), [items]);
  const err = error ? errText(error) : null;

  const tabs: { key: Tab; count: number }[] = scan
    ? [
        { key: 'outdated', count: scan.outdated.length },
        { key: 'current', count: scan.current.length },
        { key: 'ignored', count: scan.ignored.length },
      ]
    : [];

  return (
    <>
      <PageHeader
        title={t('drivers.title')}
        subtitle={t('drivers.subtitle')}
        actions={
          scan && (
            <Button onClick={() => void run()} loading={busy}>
              {t('drivers.rescan')}
            </Button>
          )
        }
      />
      {err && (
        <div className="mb-4">
          <ErrorBanner message={err.message} detail={err.detail} onClose={() => setError(null)} />
        </div>
      )}
      {!scan && (
        <Card className="flex flex-wrap items-center gap-8 p-8">
          <div className="min-w-72 flex-1 space-y-5">
            <div>
              <p className="font-semibold">{t('drivers.easyTitle')}</p>
              <p className="text-sm text-muted">{t('drivers.easyBody')}</p>
            </div>
            <div>
              <p className="font-semibold">{t('drivers.safeTitle')}</p>
              <p className="text-sm text-muted">{t('drivers.safeBody')}</p>
            </div>
            <Button variant="primary" onClick={() => void run()} loading={busy}>
              {busy ? t('drivers.scanning') : t('drivers.scanNow')}
            </Button>
            {busy && (
              <div className="max-w-sm space-y-2">
                <IndeterminateBar />
                <p className="text-xs text-muted">{t('drivers.scanningHint')}</p>
              </div>
            )}
          </div>
          <Mascot size={160} />
        </Card>
      )}
      {scan && (
        <>
          {busy && <IndeterminateBar />}
          {!scan.updateCheckOk && (
            <p className="mb-3 rounded-lg bg-warning/10 px-4 py-2 text-sm">{t('drivers.checkFailed')}</p>
          )}
          <div role="tablist" className="mb-4 flex gap-1 border-b border-border">
            {tabs.map(({ key, count }) => (
              <button
                key={key}
                role="tab"
                aria-selected={tab === key}
                onClick={() => setTab(key)}
                className={`-mb-px border-b-2 px-4 py-2 text-sm font-medium transition-colors ${
                  tab === key ? 'border-primary text-primary' : 'border-transparent text-muted hover:text-text'
                }`}
              >
                {t(`drivers.tab.${key}`)} ({count})
              </button>
            ))}
          </div>
          <div className="mb-3 flex flex-wrap items-center justify-between gap-3">
            <div>
              <h3 className="text-lg font-semibold">
                {tab === 'outdated' && t('drivers.headOutdated', { count: items.length })}
                {tab === 'current' && t('drivers.headCurrent')}
                {tab === 'ignored' && t('drivers.headIgnored')}
              </h3>
              <p className="text-sm text-muted">
                {tab === 'outdated' && t('drivers.subOutdated')}
                {tab === 'current' && t('drivers.subCurrent')}
                {tab === 'ignored' && t('drivers.subIgnored')}
              </p>
            </div>
            {tab === 'outdated' && items.length > 0 && (
              <Button variant="primary" onClick={() => void open('optional_updates')}>
                {t('drivers.openUpdate')}
              </Button>
            )}
          </div>
          {items.length === 0 && <Card className="text-center text-sm text-muted">{t(`drivers.empty.${tab}`)}</Card>}
          {groups.length > 0 && (
            <Card className="p-0">
              {groups.map(([cat, list]) => {
                const Icon = ICONS[cat] ?? Settings2;
                const shut = closed[`${tab}:${cat}`];
                return (
                  <section key={cat} className="border-b border-border last:border-b-0">
                    <button
                      className="flex w-full items-center gap-3 px-4 py-3 text-left text-sm font-semibold hover:bg-hover"
                      aria-expanded={!shut}
                      onClick={() => setClosed((c) => ({ ...c, [`${tab}:${cat}`]: !shut }))}
                    >
                      <Icon className="size-5 text-primary" aria-hidden />
                      <span className="flex-1">
                        {t(`drivers.cat.${cat}`)} ({list.length})
                      </span>
                      {shut ? <ChevronDown className="size-4" aria-hidden /> : <ChevronUp className="size-4" aria-hidden />}
                    </button>
                    {!shut && (
                      <ul>
                        {list.map((d) => (
                          <li key={d.id} className="flex items-center gap-3 border-t border-border px-4 py-3 pl-12 text-sm">
                            <div className="min-w-0 flex-1">
                              <p className="truncate font-medium">{d.name}</p>
                              {d.manufacturer && <p className="truncate text-xs text-muted">{d.manufacturer}</p>}
                            </div>
                            <span className="w-44 text-right text-xs text-muted">
                              {tab === 'outdated' && d.installedVersion ? (
                                <>
                                  {t('drivers.installedVersion')}: {d.installedVersion}
                                  <br />
                                </>
                              ) : null}
                              {tab === 'outdated' ? (
                                <span className="font-medium text-text">
                                  {t('drivers.newVersion')}: {d.newVersion || '—'}
                                </span>
                              ) : (
                                d.installedVersion
                              )}
                            </span>
                            <span className="w-36 text-right text-xs text-muted">
                              {tab === 'outdated'
                                ? d.newDate
                                  ? formatYmd(d.newDate, locale)
                                  : '—'
                                : d.installedDate
                                  ? formatYmd(d.installedDate, locale)
                                  : '—'}
                            </span>
                            <Menu
                              label={t('drivers.more')}
                              value=""
                              trigger={<MoreHorizontal className="size-5" aria-hidden />}
                              options={[
                                tab === 'ignored'
                                  ? { value: 'unignore', label: t('drivers.unignore') }
                                  : { value: 'ignore', label: t('drivers.ignore') },
                                { value: 'rollback', label: t('drivers.rollback') },
                              ]}
                              onChange={(v) => {
                                if (v === 'rollback') void open('device_manager');
                                else void toggleIgnore(d.id, v === 'ignore');
                              }}
                            />
                          </li>
                        ))}
                      </ul>
                    )}
                  </section>
                );
              })}
            </Card>
          )}
          <p className="mt-3 text-xs text-muted">{t('drivers.policy')}</p>
        </>
      )}
    </>
  );
}
