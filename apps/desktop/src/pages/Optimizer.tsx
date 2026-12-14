import { useTranslation } from 'react-i18next';
import { ShortcutList } from '../components/ShortcutList';
import { PageHeader } from '../components/ui';

const ITEMS = [
  { code: 'power', prefix: 'optimizer.power' },
  { code: 'storage_sense', prefix: 'optimizer.storage' },
  { code: 'startup_apps', prefix: 'optimizer.startupApps' },
  { code: 'background_apps', prefix: 'optimizer.background' },
];

export function Optimizer() {
  const { t } = useTranslation();
  return (
    <>
      <PageHeader title={t('optimizer.title')} subtitle={t('optimizer.subtitle')} />
      <ShortcutList items={ITEMS} />
    </>
  );
}
