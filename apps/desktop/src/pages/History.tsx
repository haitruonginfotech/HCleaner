import { ChevronDown, ChevronRight } from 'lucide-react';
import { useCallback, useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Badge, Button, Card, ErrorBanner, Modal, PageHeader } from '../components/ui';
import { api, type CleanupItemRecord, type CleanupRecord } from '../lib/api';
import { toAppError, type AppError } from '../lib/errors';
import { formatBytes, formatDate, formatDuration } from '../lib/format';
import { useErrorText } from '../lib/useError';

const PAGE = 25;

export function HistoryPage() {
  const { t, i18n } = useTranslation();
  const locale = i18n.language;
  const errText = useErrorText();
  const [rows, setRows] = useState<CleanupRecord[]>([]);
  const [more, setMore] = useState(false);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<AppError | null>(null);
  const [open, setOpen] = useState<string | null>(null);
  const [details, setDetails] = useState<Record<string, CleanupItemRecord[]>>({});
  const [confirmClear, setConfirmClear] = useState(false);

  const load = useCallback(async (offset: number) => {
    try {
      const page = await api.history(PAGE, offset);
      setRows((r) => (offset === 0 ? page : [...r, ...page]));
      setMore(page.length === PAGE);
    } catch (e) {
      setError(toAppError(e));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load(0);
  }, [load]);

  async function toggle(id: string) {
    if (open === id) return setOpen(null);
    setOpen(id);
    if (!details[id]) {
      try {
        const items = await api.historyItems(id);
        setDetails((d) => ({ ...d, [id]: items }));
      } catch (e) {
        setError(toAppError(e));
      }
    }
  }

  async function clear() {
    setConfirmClear(false);
    try {
      await api.clearHistory();
      setRows([]);
      setMore(false);
      setDetails({});
    } catch (e) {
      setError(toAppError(e));
    }
  }

  const err = error ? errText(error) : null;

  return (
    <>
      <PageHeader
        title={t('history.title')}
        subtitle={t('history.subtitle')}
        actions={
          rows.length > 0 ? (
            <Button variant="secondary" onClick={() => setConfirmClear(true)}>
              {t('history.clear')}
            </Button>
          ) : undefined
        }
      />
      {err && <ErrorBanner message={err.message} detail={err.detail} onClose={() => setError(null)} />}
      {loading && <p className="text-muted">{t('common.loading')}</p>}
      {!loading && rows.length === 0 && <Card className="text-center text-sm text-muted">{t('history.empty')}</Card>}

      <ul className="space-y-2">
        {rows.map((c) => (
          <li key={c.id} className="rounded-[var(--radius-card)] border border-border bg-surface">
            <button
              type="button"
              onClick={() => void toggle(c.id)}
              aria-expanded={open === c.id}
              className="flex w-full items-center gap-3 px-4 py-3 text-left"
            >
              {open === c.id ? <ChevronDown className="size-4 text-muted" /> : <ChevronRight className="size-4 text-muted" />}
              <span className="font-medium">{formatDate(c.startedUnix, locale)}</span>
              {c.dryRun && <Badge tone="primary">{t('history.dryRunTag')}</Badge>}
              {c.cancelled && <Badge tone="warning">{t('history.stopped')}</Badge>}
              <span className="ml-auto text-sm text-muted">
                {c.dryRun
                  ? t('history.wouldSummary', { items: c.wouldRecycleItems, size: formatBytes(c.wouldRecycleBytes, locale) })
                  : t('history.summary', { items: c.recycledItems, size: formatBytes(c.recycledBytes, locale) })}
              </span>
              {c.skippedItems > 0 && <Badge tone="warning">{t('history.skipped', { count: c.skippedItems })}</Badge>}
              {c.failedItems > 0 && <Badge tone="danger">{t('history.failed', { count: c.failedItems })}</Badge>}
              <span className="text-xs text-muted">{formatDuration(c.durationMs)}</span>
            </button>
            {open === c.id && (
              <ul className="divide-y divide-border border-t border-border text-sm">
                {(details[c.id] ?? []).map((i, idx) => (
                  <li key={idx} className="flex items-center gap-3 px-4 py-2">
                    <span className="min-w-0 flex-1 truncate" title={i.displayPath}>
                      {i.displayPath}
                    </span>
                    {i.outcome === 'skipped' && i.detail && (
                      <span className="text-xs text-muted">{t(`reject.${i.detail}`, { defaultValue: i.detail })}</span>
                    )}
                    <span className="w-24 text-right tabular-nums">{formatBytes(i.logicalBytes, locale)}</span>
                    <Badge tone={i.outcome === 'recycled' || i.outcome === 'would_recycle' ? 'success' : i.outcome === 'failed' ? 'danger' : 'neutral'}>
                      {t(`run.outcome_${i.outcome}`)}
                    </Badge>
                  </li>
                ))}
              </ul>
            )}
          </li>
        ))}
      </ul>

      {more && (
        <div className="mt-4 text-center">
          <Button onClick={() => void load(rows.length)}>{t('history.more')}</Button>
        </div>
      )}

      <Modal
        open={confirmClear}
        onOpenChange={setConfirmClear}
        title={t('history.clear')}
        description={t('history.clearConfirm')}
        footer={
          <>
            <Button variant="ghost" onClick={() => setConfirmClear(false)}>
              {t('common.cancel')}
            </Button>
            <Button variant="danger" onClick={() => void clear()}>
              {t('history.clear')}
            </Button>
          </>
        }
      >
        <p className="text-sm text-muted">{t('history.clearConfirm')}</p>
      </Modal>
    </>
  );
}
