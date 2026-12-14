import { RefreshCw } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Badge, Button, Card, ErrorBanner, Input, Modal, PageHeader, Select } from '../components/ui';
import { api, type InstalledApp } from '../lib/api';
import { toAppError, type AppError } from '../lib/errors';
import { formatBytes, formatNumber } from '../lib/format';
import { filterApps, sortApps, type AppSort } from '../lib/apps';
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

  const load = () =>
    api
      .installedApps()
      .then((a) => {
        setApps(a);
        setError(null);
      })
      .catch((e) => setError(toAppError(e)));

  useEffect(() => {
    void load();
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
      {started && (
        <p className="mb-4 rounded-lg bg-primary/10 px-4 py-2 text-sm">{t('uninstaller.started', { name: started })}</p>
      )}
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
        </Select>
        {apps && <span className="text-sm text-muted">{t('uninstaller.count', { count: shown.length })}</span>}
      </div>
      {apps && shown.length === 0 && <Card className="text-center text-sm text-muted">{t('uninstaller.empty')}</Card>}
      {shown.length > 0 && (
        <Card>
          <ul className="divide-y divide-border">
            {shown.map((a) => (
              <li key={a.id} className="flex items-center gap-3 py-3 text-sm">
                <div className="min-w-0 flex-1">
                  <p className="font-medium">
                    {a.name} {a.version && <span className="font-normal text-muted">{a.version}</span>}
                  </p>
                  <p className="truncate text-xs text-muted">{[a.publisher, a.installDate].filter(Boolean).join(' · ')}</p>
                </div>
                {a.scope === 'user' && <Badge>{t('uninstaller.userScope')}</Badge>}
                <span className="w-24 text-right tabular-nums text-muted">
                  {a.sizeBytes > 0 ? formatBytes(a.sizeBytes, locale) : '—'}
                </span>
                <Button onClick={() => setPending(a)}>{t('uninstaller.uninstall')}</Button>
              </li>
            ))}
          </ul>
        </Card>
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
