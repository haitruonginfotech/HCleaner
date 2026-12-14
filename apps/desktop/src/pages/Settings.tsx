import { useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { Button, Card, CardTitle, ErrorBanner, Input, Modal, PageHeader, Select, Switch } from '../components/ui';
import { useErrorText } from '../lib/useError';
import { checkForUpdate, type UpdateCheck } from '../lib/updater';
import { useSettings } from '../store/settings';

const MB = 1024 * 1024;

function Field({ label, hint, children }: { label: string; hint?: string; children: ReactNode }) {
  return (
    <div className="flex flex-wrap items-center justify-between gap-4 border-b border-border py-3 last:border-b-0">
      <div className="max-w-md">
        <p className="text-sm font-medium">{label}</p>
        {hint && <p className="mt-0.5 text-xs text-muted">{hint}</p>}
      </div>
      {children}
    </div>
  );
}

function num(v: string, max: number): number {
  const n = Math.floor(Number(v));
  return Number.isFinite(n) ? Math.max(0, Math.min(max, n)) : 0;
}

export function SettingsPage() {
  const { t } = useTranslation();
  const errText = useErrorText();
  const { settings: s, update, reset, error } = useSettings();
  const [confirmReset, setConfirmReset] = useState(false);
  const err = error ? errText(error) : null;

  return (
    <>
      <PageHeader title={t('settings.title')} subtitle={t('settings.subtitle')} />
      {err && <ErrorBanner message={err.message} detail={err.detail} />}

      <div className="space-y-4">
        <Card>
          <CardTitle>{t('settings.appearance')}</CardTitle>
          <Field label={t('settings.language')}>
            <Select value={s.language} onChange={(e) => void update({ language: e.target.value as typeof s.language })}>
              <option value="system">{t('settings.languageSystem')}</option>
              <option value="en">English</option>
              <option value="vi">Tiếng Việt</option>
            </Select>
          </Field>
          <Field label={t('settings.theme')}>
            <Select value={s.theme} onChange={(e) => void update({ theme: e.target.value as typeof s.theme })}>
              <option value="system">{t('settings.themeSystem')}</option>
              <option value="light">{t('settings.themeLight')}</option>
              <option value="dark">{t('settings.themeDark')}</option>
            </Select>
          </Field>
        </Card>

        <Card>
          <CardTitle>{t('settings.scanning')}</CardTitle>
          <Field label={t('settings.profile')} hint={t('settings.profileHint')}>
            <Select
              value={s.performanceProfile}
              onChange={(e) => void update({ performanceProfile: e.target.value as typeof s.performanceProfile })}
            >
              <option value="eco">{t('settings.eco')}</option>
              <option value="balanced">{t('settings.balanced')}</option>
              <option value="performance">{t('settings.performance')}</option>
            </Select>
          </Field>
          <Field label={t('settings.minAge')} hint={t('settings.minAgeHint')}>
            <Input
              type="number"
              min={0}
              max={3650}
              className="w-28"
              value={s.minFileAgeDays}
              onChange={(e) => void update({ minFileAgeDays: num(e.target.value, 3650) })}
            />
          </Field>
          <Field label={t('settings.minSize')}>
            <Input
              type="number"
              min={0}
              className="w-28"
              value={Math.round(s.minFileSizeBytes / MB)}
              onChange={(e) => void update({ minFileSizeBytes: num(e.target.value, 1_000_000) * MB })}
            />
          </Field>
        </Card>

        <Card>
          <CardTitle>{t('settings.cleanup')}</CardTitle>
          <Field label={t('settings.dryRunDefault')} hint={t('settings.dryRunDefaultHint')}>
            <Switch checked={s.dryRunByDefault} onCheckedChange={(v) => void update({ dryRunByDefault: v })} label={t('settings.dryRunDefault')} />
          </Field>
          <Field label={t('settings.retention')} hint={t('settings.retentionHint')}>
            <Input
              type="number"
              min={0}
              max={3650}
              className="w-28"
              value={s.historyRetentionDays}
              onChange={(e) => void update({ historyRetentionDays: num(e.target.value, 3650) })}
            />
          </Field>
        </Card>

        <Card>
          <CardTitle>{t('settings.updates')}</CardTitle>
          <Field label={t('settings.checkOnStart')} hint={t('settings.checkOnStartHint')}>
            <Switch
              checked={s.checkUpdatesOnStart}
              onCheckedChange={(v) => void update({ checkUpdatesOnStart: v })}
              label={t('settings.checkOnStart')}
            />
          </Field>
          <div className="pt-3">
            <UpdateChecker />
          </div>
        </Card>

        <div>
          <Button variant="secondary" onClick={() => setConfirmReset(true)}>
            {t('settings.reset')}
          </Button>
        </div>
      </div>

      <Modal
        open={confirmReset}
        onOpenChange={setConfirmReset}
        title={t('settings.reset')}
        footer={
          <>
            <Button variant="ghost" onClick={() => setConfirmReset(false)}>
              {t('common.cancel')}
            </Button>
            <Button
              variant="primary"
              onClick={() => {
                setConfirmReset(false);
                void reset();
              }}
            >
              {t('common.confirm')}
            </Button>
          </>
        }
      >
        <p className="text-sm">{t('settings.resetConfirm')}</p>
      </Modal>
    </>
  );
}

export function UpdateChecker() {
  const { t } = useTranslation();
  const [state, setState] = useState<'idle' | 'checking' | 'installing'>('idle');
  const [result, setResult] = useState<UpdateCheck | null>(null);

  async function check() {
    setState('checking');
    setResult(await checkForUpdate());
    setState('idle');
  }

  return (
    <div className="space-y-2 text-sm">
      <div className="flex flex-wrap items-center gap-3">
        <Button onClick={() => void check()} loading={state === 'checking'}>
          {state === 'checking' ? t('update.checking') : t('update.check')}
        </Button>
        {result?.status === 'up-to-date' && <span className="text-success">{t('update.upToDate')}</span>}
        {result?.status === 'unavailable' && <span className="text-muted">{t('update.unavailable')}</span>}
        {result?.status === 'available' && (
          <>
            <span className="font-medium">{t('update.available', { version: result.version })}</span>
            <Button
              variant="primary"
              loading={state === 'installing'}
              onClick={async () => {
                setState('installing');
                try {
                  await result.install();
                } finally {
                  setState('idle');
                }
              }}
            >
              {state === 'installing' ? t('update.installing') : t('update.install')}
            </Button>
          </>
        )}
      </div>
      {result?.status === 'unavailable' && <p className="text-xs text-muted">{t('update.unavailableDetail')}</p>}
      {result?.status === 'available' && result.notes && (
        <pre className="max-h-40 overflow-auto whitespace-pre-wrap rounded-lg bg-surface-2 p-3 text-xs">{result.notes}</pre>
      )}
    </div>
  );
}
