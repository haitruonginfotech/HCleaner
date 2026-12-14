import { useTranslation } from 'react-i18next';
import { ShortcutList } from '../components/ShortcutList';
import { Card, PageHeader } from '../components/ui';

const ITEMS = [
  { code: 'optional_updates', prefix: 'drivers.optional' },
  { code: 'windows_update', prefix: 'drivers.windowsUpdate' },
  { code: 'device_manager', prefix: 'drivers.deviceManager' },
];

export function DriverUpdater() {
  const { t } = useTranslation();
  return (
    <>
      <PageHeader title={t('drivers.title')} subtitle={t('drivers.subtitle')} />
      <Card className="mb-4 text-sm text-muted">{t('drivers.policy')}</Card>
      <ShortcutList items={ITEMS} />
    </>
  );
}
