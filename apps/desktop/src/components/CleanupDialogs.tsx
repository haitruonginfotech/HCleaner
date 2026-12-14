import { CircleCheck, TriangleAlert } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { baseName, formatBytes, formatDuration, formatNumber } from '../lib/format';
import { useClean } from '../store/clean';
import { RiskBadge } from './ResultsTable';
import { Badge, Button, Modal, Progress, Switch } from './ui';

export function CleanupDialogs() {
  const { t, i18n } = useTranslation();
  const locale = i18n.language;
  const s = useClean();
  const { plan, result } = s;

  return (
    <>
      <Modal
        open={s.dialog === 'preview'}
        onOpenChange={(o) => !o && void s.closeDialog()}
        title={t('preview.title')}
        description={t('preview.intro')}
        wide
        footer={
          <>
            <Button variant="ghost" onClick={() => void s.closeDialog()}>
              {t('preview.back')}
            </Button>
            <Button variant="primary" disabled={!plan || s.planLoading} onClick={() => void s.confirm()}>
              {s.dryRun ? t('preview.confirmDry') : t('preview.confirm')}
            </Button>
          </>
        }
      >
        {s.planLoading || !plan ? (
          <p className="text-muted">{t('preview.preparing')}</p>
        ) : (
          <div className="space-y-4">
            <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg bg-surface-2 px-4 py-3">
              <p className="text-sm font-medium">
                {t('preview.totals', {
                  items: formatNumber(plan.totalItems, locale),
                  files: formatNumber(plan.totalFiles, locale),
                  size: formatBytes(plan.logicalBytes, locale),
                })}
              </p>
              <label className="flex items-center gap-2 text-sm">
                <Switch checked={s.dryRun} onCheckedChange={(v) => void s.setDryRun(v)} label={t('preview.dryRun')} />
                {t('preview.dryRun')}
              </label>
            </div>

            {plan.reviewRequiredItems > 0 && (
              <div className="flex items-start gap-2 rounded-lg border border-warning/40 bg-warning/10 px-4 py-3 text-sm">
                <TriangleAlert className="mt-0.5 size-4 shrink-0 text-warning" aria-hidden />
                <p>{t('preview.reviewWarning', { count: plan.reviewRequiredItems })}</p>
              </div>
            )}

            <ul className="max-h-[34vh] divide-y divide-border overflow-auto rounded-lg border border-border text-sm">
              {plan.items.map((i) => (
                <li key={i.id} className="flex items-center gap-3 px-3 py-2">
                  <div className="min-w-0 flex-1">
                    <p className="truncate font-medium" title={i.path}>
                      {baseName(i.path)}
                    </p>
                    <p className="truncate text-xs text-muted">{t(`consequence.${i.consequence}`)}</p>
                  </div>
                  <RiskBadge risk={i.risk} />
                  <span className="w-24 text-right tabular-nums">{formatBytes(i.logicalBytes, locale)}</span>
                </li>
              ))}
            </ul>

            <ul className="space-y-1 text-xs text-muted">
              {plan.regenerableBytes > 0 && (
                <li>{t('preview.regenerable', { size: formatBytes(plan.regenerableBytes, locale) })}</li>
              )}
              <li>{t('preview.recycleNote')}</li>
              <li>{t('preview.revalidate')}</li>
            </ul>
          </div>
        )}
      </Modal>

      <Modal
        open={s.dialog === 'running'}
        onOpenChange={() => undefined}
        dismissible={false}
        title={s.dryRun ? t('run.titleDry') : t('run.title')}
        footer={
          <Button variant="secondary" onClick={() => void s.cancel()}>
            {t('run.cancel')}
          </Button>
        }
      >
        <p className="mb-2 text-sm">
          {t('run.progress', { done: s.cleanupProgress?.done ?? 0, total: s.cleanupProgress?.total ?? 0 })}
        </p>
        <Progress
          value={s.cleanupProgress && s.cleanupProgress.total ? (s.cleanupProgress.done / s.cleanupProgress.total) * 100 : 0}
          label={t('run.title')}
        />
      </Modal>

      <Modal
        open={s.dialog === 'result' && !!result}
        onOpenChange={(o) => !o && void s.closeDialog()}
        title={result ? (result.cancelled ? t('run.cancelledTitle') : result.dryRun ? t('run.doneDryTitle') : t('run.doneTitle')) : ''}
        wide
        footer={
          <Button variant="primary" onClick={() => void s.closeDialog()}>
            {t('common.close')}
          </Button>
        }
      >
        {result && (
          <div className="space-y-4 text-sm">
            <div className="flex items-start gap-2">
              <CircleCheck className="mt-0.5 size-5 shrink-0 text-success" aria-hidden />
              <div className="space-y-1">
                {result.dryRun ? (
                  <p className="font-medium">
                    {t('run.wouldRecycle', { count: result.wouldRecycleItems, size: formatBytes(result.wouldRecycleBytes, locale) })}
                  </p>
                ) : (
                  <p className="font-medium">
                    {t('run.recycled', {
                      count: result.recycledItems,
                      size: formatBytes(result.recycledBytes, locale),
                      files: formatNumber(result.recycledFiles, locale),
                    })}
                  </p>
                )}
                <p className="flex flex-wrap gap-2 text-muted">
                  {result.skippedItems > 0 && <Badge tone="warning">{t('run.skipped', { count: result.skippedItems })}</Badge>}
                  {result.failedItems > 0 && <Badge tone="danger">{t('run.failed', { count: result.failedItems })}</Badge>}
                  {result.cancelledItems > 0 && <Badge>{t('run.cancelledItems', { count: result.cancelledItems })}</Badge>}
                  <span>{formatDuration(result.durationMs)}</span>
                </p>
                {result.dryRun && <p className="text-muted">{t('run.nothing')}</p>}
              </div>
            </div>

            {!result.dryRun && result.freeSpace.some((f) => f.before !== null && f.after !== null) && (
              <div className="rounded-lg bg-surface-2 px-4 py-3">
                <ul className="space-y-1">
                  {result.freeSpace.map((f) => (
                    <li key={f.root} className="flex flex-wrap justify-between gap-2">
                      <span className="text-muted">{f.root}</span>
                      <span>
                        {t('run.freeBefore')}: {f.before !== null ? formatBytes(f.before, locale) : '—'} · {t('run.freeAfter')}:{' '}
                        {f.after !== null ? formatBytes(f.after, locale) : '—'}
                      </span>
                    </li>
                  ))}
                </ul>
                <p className="mt-2 text-xs text-muted">{t('run.freeNote')}</p>
              </div>
            )}

            <div>
              <h3 className="mb-2 font-semibold">{t('run.details')}</h3>
              <ul className="max-h-[30vh] divide-y divide-border overflow-auto rounded-lg border border-border">
                {result.items.map((i) => (
                  <li key={i.itemId} className="flex items-center gap-3 px-3 py-2">
                    <span className="min-w-0 flex-1 truncate" title={i.path}>
                      {baseName(i.path)}
                    </span>
                    {i.reason && <span className="text-xs text-muted">{t(`reject.${i.reason}`, { defaultValue: i.reason })}</span>}
                    {i.outcome === 'failed' && i.detail && (
                      <span className="max-w-[40%] truncate text-xs text-danger" title={i.detail}>
                        {i.detail}
                      </span>
                    )}
                    <Badge
                      tone={
                        i.outcome === 'recycled' || i.outcome === 'would_recycle'
                          ? 'success'
                          : i.outcome === 'failed'
                            ? 'danger'
                            : i.outcome === 'skipped'
                              ? 'warning'
                              : 'neutral'
                      }
                    >
                      {t(`run.outcome_${i.outcome}`)}
                    </Badge>
                  </li>
                ))}
              </ul>
            </div>
          </div>
        )}
      </Modal>
    </>
  );
}
