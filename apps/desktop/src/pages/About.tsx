import { ShieldCheck } from 'lucide-react';
import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Card, CardTitle, ErrorBanner, PageHeader } from '../components/ui';
import { api, type AppInfo } from '../lib/api';
import { useSettings } from '../store/settings';
import { UpdateChecker } from './Settings';
import { checkForUpdate } from '../lib/updater';

export function About() {
  const { t } = useTranslation();
  const [info, setInfo] = useState<AppInfo | null>(null);
  const checkOnStart = useSettings((s) => s.settings.checkUpdatesOnStart);
  const [hint, setHint] = useState<string | null>(null);

  useEffect(() => {
    api.appInfo().then(setInfo).catch(() => undefined);
  }, []);

  // The only network access in the app, and only when the user opted in.
  useEffect(() => {
    if (!checkOnStart) return;
    void checkForUpdate().then((r) => setHint(r.status === 'available' ? t('update.available', { version: r.version }) : null));
  }, [checkOnStart, t]);

  return (
    <>
      <PageHeader title={t('about.title')} subtitle={t('app.tagline')} />
      {info?.databaseRecovered && <ErrorBanner message={t('about.dbRecovered')} />}
      {hint && <p className="mb-4 rounded-lg bg-primary/10 px-4 py-2 text-sm text-primary">{hint}</p>}

      <div className="grid gap-4 lg:grid-cols-2">
        <Card>
          <dl className="space-y-2 text-sm">
            <Line label={t('about.version')} value={info?.version ?? '—'} />
            <Line label={t('about.publisher')} value={info?.publisher ?? '—'} />
            <Line label={t('about.repository')} value={info?.repository ?? '—'} mono />
            <Line label={t('about.dataFolder')} value={info?.dataDir ?? '—'} mono />
          </dl>
          <div className="mt-4 border-t border-border pt-4">
            <UpdateChecker />
          </div>
        </Card>

        <Card>
          <CardTitle right={<ShieldCheck className="size-4 text-success" aria-hidden />}>{t('about.privacyTitle')}</CardTitle>
          <p className="text-sm text-muted">{t('about.privacyBody')}</p>
        </Card>

        <Card className="lg:col-span-2">
          <CardTitle>{t('about.safetyTitle')}</CardTitle>
          <ul className="list-disc space-y-1 pl-5 text-sm">
            <li>{t('about.safety1')}</li>
            <li>{t('about.safety2')}</li>
            <li>{t('about.safety3')}</li>
            <li>{t('about.safety4')}</li>
            <li>{t('about.safety5')}</li>
            <li>{t('about.noWarranty')}</li>
          </ul>
        </Card>
      </div>
    </>
  );
}

function Line({ label, value, mono }: { label: string; value: string; mono?: boolean }) {
  return (
    <div className="flex justify-between gap-4">
      <dt className="text-muted">{label}</dt>
      <dd className={`break-all text-right ${mono ? 'font-mono text-xs' : 'font-medium'}`}>{value}</dd>
    </div>
  );
}
