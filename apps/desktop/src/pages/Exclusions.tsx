import { Trash2 } from 'lucide-react';
import { useCallback, useEffect, useState, type FormEvent } from 'react';
import { useTranslation } from 'react-i18next';
import { Badge, Button, Card, ErrorBanner, IconButton, Input, PageHeader } from '../components/ui';
import { api, type ExclusionRecord } from '../lib/api';
import { toAppError, type AppError } from '../lib/errors';
import { formatDate } from '../lib/format';
import { useErrorText } from '../lib/useError';

export function Exclusions() {
  const { t, i18n } = useTranslation();
  const errText = useErrorText();
  const [rows, setRows] = useState<ExclusionRecord[]>([]);
  const [path, setPath] = useState('');
  const [error, setError] = useState<AppError | null>(null);

  const load = useCallback(async () => {
    try {
      setRows(await api.exclusions());
    } catch (e) {
      setError(toAppError(e));
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  async function add(e: FormEvent) {
    e.preventDefault();
    if (!path.trim()) return;
    try {
      await api.addExclusion(path.trim());
      setPath('');
      setError(null);
      await load();
    } catch (err) {
      setError(toAppError(err));
    }
  }

  async function remove(p: string) {
    try {
      await api.removeExclusion(p);
      await load();
    } catch (err) {
      setError(toAppError(err));
    }
  }

  const err = error ? errText(error) : null;

  return (
    <>
      <PageHeader title={t('exclusions.title')} subtitle={t('exclusions.subtitle')} />
      {err && <ErrorBanner message={err.message} detail={err.detail} onClose={() => setError(null)} />}

      <Card className="mb-4">
        <form onSubmit={(e) => void add(e)} className="flex flex-wrap items-end gap-3">
          <label className="flex min-w-[280px] flex-1 flex-col gap-1 text-sm">
            <span className="text-muted">{t('exclusions.addLabel')}</span>
            <Input value={path} onChange={(e) => setPath(e.target.value)} placeholder={t('exclusions.placeholder')} spellCheck={false} />
          </label>
          <Button type="submit" variant="primary" disabled={!path.trim()}>
            {t('common.add')}
          </Button>
        </form>
      </Card>

      {rows.length === 0 ? (
        <Card className="text-center text-sm text-muted">{t('exclusions.empty')}</Card>
      ) : (
        <ul className="divide-y divide-border rounded-[var(--radius-card)] border border-border bg-surface">
          {rows.map((r) => (
            <li key={r.path} className="flex items-center gap-3 px-4 py-3 text-sm">
              <Badge>{r.kind === 'folder' ? t('exclusions.kindFolder') : t('exclusions.kindFile')}</Badge>
              <span className="min-w-0 flex-1 truncate font-mono text-xs" title={r.path}>
                {r.path}
              </span>
              <span className="text-xs text-muted">
                {t('exclusions.added')} {formatDate(r.createdUnix, i18n.language)}
              </span>
              <IconButton label={t('common.remove')} onClick={() => void remove(r.path)}>
                <Trash2 className="size-4" />
              </IconButton>
            </li>
          ))}
        </ul>
      )}
    </>
  );
}
