import { RefreshCw } from 'lucide-react';
import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { AppAvatar } from '../components/AppAvatar';
import { Button, Card, ErrorBanner, Modal, PageHeader } from '../components/ui';
import { api, type AppUpdate } from '../lib/api';
import { toAppError, type AppError } from '../lib/errors';
import { useErrorText } from '../lib/useError';
import { useProgramIcons } from '../lib/useProgramIcons';

export function SoftwareUpdater() {
  const { t } = useTranslation();
  const errText = useErrorText();
  const [updates, setUpdates] = useState<AppUpdate[] | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<AppError | null>(null);
  const [pending, setPending] = useState<AppUpdate | null>(null);
  const [started, setStarted] = useState<string | null>(null);

  const load = async () => {
    setLoading(true);
    try {
      setUpdates(await api.softwareUpdates());
      setError(null);
    } catch (e) {
      setError(toAppError(e));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void load();
  }, []);

  const confirm = async () => {
    if (!pending) return;
    const u = pending;
    setPending(null);
    try {
      await api.startSoftwareUpdate(u.id);
      setStarted(u.name);
      setError(null);
    } catch (e) {
      setError(toAppError(e));
    }
  };

  const icons = useProgramIcons((updates ?? []).map((u) => u.name));
  const err = error ? errText(error) : null;

  return (
    <>
      <PageHeader
        title={t('updater.title')}
        subtitle={t('updater.subtitle')}
        actions={
          <Button disabled={loading} onClick={() => void load()}>
            <RefreshCw className="size-4" aria-hidden />
            {t('updater.check')}
          </Button>
        }
      />
      {err && (
        <div className="mb-4">
          <ErrorBanner message={err.message} detail={err.detail} onClose={() => setError(null)} />
        </div>
      )}
      {started && <p className="mb-4 rounded-lg bg-primary/10 px-4 py-2 text-sm">{t('updater.started', { name: started })}</p>}
      {loading && <p className="text-sm text-muted">{t('updater.checking')}</p>}
      {updates && !loading && updates.length === 0 && (
        <Card className="text-center text-sm text-muted">{t('updater.upToDate')}</Card>
      )}
      {updates && updates.length > 0 && (
        <Card>
          <ul className="divide-y divide-border">
            {updates.map((u) => (
              <li key={u.id} className="flex items-center gap-3 py-3 text-sm">
                <AppAvatar name={u.name} icon={icons[u.name]} />
                <div className="min-w-0 flex-1">
                  <p className="font-medium">{u.name}</p>
                  <p className="truncate text-xs text-muted">{u.id}</p>
                </div>
                <span className="tabular-nums text-muted">
                  {u.version} → {u.available}
                </span>
                <Button onClick={() => setPending(u)}>{t('updater.update')}</Button>
              </li>
            ))}
          </ul>
        </Card>
      )}
      <Modal
        open={!!pending}
        onOpenChange={(o) => !o && setPending(null)}
        title={t('updater.confirmTitle', { name: pending?.name ?? '' })}
        description={t('updater.confirmBody')}
        footer={
          <>
            <Button variant="ghost" onClick={() => setPending(null)}>
              {t('preview.back')}
            </Button>
            <Button variant="primary" onClick={() => void confirm()}>
              {t('updater.openWinget')}
            </Button>
          </>
        }
      >
        <p className="text-sm text-muted">
          {pending?.version} → {pending?.available}
        </p>
      </Modal>
    </>
  );
}
