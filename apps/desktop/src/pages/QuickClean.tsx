import { ListChecks, LoaderCircle, ScanSearch } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { CleanupDialogs } from '../components/CleanupDialogs';
import { RulePicker } from '../components/RulePicker';
import { ResultsTable } from '../components/ResultsTable';
import { Badge, Button, Card, CardTitle, ErrorBanner, IndeterminateBar, Input, PageHeader, Progress, Select } from '../components/ui';
import { formatBytes, formatDuration, formatNumber } from '../lib/format';
import { selectionTotals } from '../lib/selection';
import { useErrorText } from '../lib/useError';
import { useClean } from '../store/clean';
import { useSettings } from '../store/settings';

const SKIP_KEYS = ['tooNew', 'excluded', 'reparsePoint', 'cloudPlaceholder', 'protected', 'tooSmall', 'unreadableEntries'] as const;
const SKIP_I18N: Record<(typeof SKIP_KEYS)[number], string> = {
  tooNew: 'clean.skipped_too_new',
  excluded: 'clean.skipped_excluded',
  reparsePoint: 'clean.skipped_reparse_point',
  cloudPlaceholder: 'clean.skipped_cloud_placeholder',
  protected: 'clean.skipped_protected',
  tooSmall: 'clean.skipped_too_small',
  unreadableEntries: 'clean.skipped_unreadable_entries',
};

/** Quick Clean scans every rule; Custom Clean lets the user pick which rules to scan. */
export function QuickClean() {
  return <CleanPage />;
}

export function CleanPage({ custom = false }: { custom?: boolean }) {
  const { t, i18n } = useTranslation();
  const locale = i18n.language;
  const errText = useErrorText();
  const s = useClean();
  const dryRunDefault = useSettings((x) => x.settings.dryRunByDefault);
  const [filterRule, setFilterRule] = useState('all');
  const [query, setQuery] = useState('');
  const [picking, setPicking] = useState(true);

  useEffect(() => {
    void s.restore();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const items = useMemo(() => {
    const all = s.scan?.items ?? [];
    const q = query.trim().toLowerCase();
    return all.filter((i) => (filterRule === 'all' || i.ruleId === filterRule) && (!q || i.path.toLowerCase().includes(q)));
  }, [s.scan, filterRule, query]);

  const totals = useMemo(() => selectionTotals(s.scan?.items ?? [], s.selected), [s.scan, s.selected]);
  const visibleSelected = items.filter((i) => s.selected.has(i.id)).length;
  const allState: boolean | 'indeterminate' =
    items.length > 0 && visibleSelected === items.length ? true : visibleSelected === 0 ? false : 'indeterminate';

  const err = s.error ? errText(s.error) : null;
  const scanning = s.phase === 'scanning';
  const showPicker = custom && picking && !scanning;
  const p = s.progress;

  return (
    <>
      <PageHeader
        title={custom ? t('custom.title') : t('clean.title')}
        subtitle={custom ? t('custom.subtitle') : t('clean.subtitle')}
        actions={
          s.scan && !scanning && !showPicker ? (
            <>
              {custom && (
                <Button onClick={() => setPicking(true)}>
                  <ListChecks className="size-4" aria-hidden />
                  {t('custom.change')}
                </Button>
              )}
              <Button onClick={() => void s.startScan(custom ? (s.scanRuleIds ?? undefined) : undefined)}>
                <ScanSearch className="size-4" aria-hidden />
                {t('clean.rescan')}
              </Button>
            </>
          ) : undefined
        }
      />
      {err && <ErrorBanner message={err.message} detail={err.detail} onClose={s.clearError} />}

      {showPicker && (
        <RulePicker
          onScan={(ids) => {
            setPicking(false);
            void s.startScan(ids);
          }}
          onCancel={s.scan ? () => setPicking(false) : undefined}
        />
      )}

      {!custom && !s.scan && !scanning && (
        <Card className="mx-auto mt-10 max-w-xl text-center">
          <ScanSearch className="mx-auto mb-3 size-10 text-primary" aria-hidden />
          <h2 className="text-lg font-semibold">{t('clean.startTitle')}</h2>
          <p className="mx-auto mt-2 max-w-md text-sm text-muted">{t('clean.startBody')}</p>
          <Button variant="primary" className="mt-5" onClick={() => void s.startScan()}>
            {t('clean.scan')}
          </Button>
        </Card>
      )}

      {scanning && (
        <Card>
          <div className="flex items-center justify-between">
            <h2 className="flex items-center gap-2 font-semibold">
              <LoaderCircle className="size-4 animate-spin text-primary" aria-hidden />
              {t('clean.scanning')}
            </h2>
            <Button onClick={() => void s.cancel()}>{t('clean.cancelScan')}</Button>
          </div>
          <div className="mt-4">
            {p && p.rulesTotal > 0 ? (
              <Progress value={(p.rulesDone / p.rulesTotal) * 100} label={t('clean.scanning')} />
            ) : (
              <IndeterminateBar />
            )}
          </div>
          <dl className="mt-4 grid grid-cols-2 gap-4 text-sm sm:grid-cols-4">
            <Stat label={t('clean.examined')} value={formatNumber(p?.entriesExamined ?? 0, locale)} />
            <Stat label={t('clean.found')} value={formatNumber(p?.itemsFound ?? 0, locale)} />
            <Stat label={t('clean.bytesFound')} value={formatBytes(p?.bytesFound ?? 0, locale)} />
            <Stat label={t('clean.locations')} value={p ? `${p.rulesDone} / ${p.rulesTotal}` : '—'} />
          </dl>
        </Card>
      )}

      {s.scan && !scanning && !showPicker && (
        <div className="space-y-4">
          {s.scan.cancelled && <p className="rounded-lg bg-warning/10 px-4 py-2 text-sm text-warning">{t('clean.cancelled')}</p>}

          <div className="flex flex-wrap items-center gap-x-6 gap-y-2 text-sm">
            <span className="font-semibold">{t('clean.summaryItems', { count: s.scan.totals.items })}</span>
            <span className="text-primary">
              {t('clean.summaryReclaimable', { size: formatBytes(s.scan.totals.estimatedReclaimableBytes, locale) })}
            </span>
            <span className="text-muted">{t('clean.duration', { time: formatDuration(s.scan.durationMs) })}</span>
          </div>

          {s.scan.warnings.length > 0 && (
            <ul className="space-y-1 text-xs text-warning">
              {s.scan.warnings.map((w, i) => (
                <li key={`${w.ruleId}-${i}`}>
                  {t(`warning.${w.code}`, { defaultValue: w.code })} ({t(`rules.${w.ruleId}`, { defaultValue: w.ruleId })})
                </li>
              ))}
            </ul>
          )}

          {s.scan.items.length === 0 ? (
            <Card className="text-center text-sm text-muted">{t('clean.empty')}</Card>
          ) : (
            <>
              <div className="flex flex-wrap items-center gap-2">
                <Select value={filterRule} onChange={(e) => setFilterRule(e.target.value)} aria-label={t('clean.colLocation')}>
                  <option value="all">{t('clean.filterAll')}</option>
                  {s.scan.rules
                    .filter((r) => r.items > 0)
                    .map((r) => (
                      <option key={r.ruleId} value={r.ruleId}>
                        {t(`rules.${r.ruleId}`, { defaultValue: r.name })} ({r.items})
                      </option>
                    ))}
                </Select>
                <Input
                  value={query}
                  onChange={(e) => setQuery(e.target.value)}
                  placeholder={t('clean.search')}
                  aria-label={t('clean.search')}
                  className="w-64"
                />
                <div className="ml-auto flex gap-2">
                  <Button variant="ghost" onClick={s.selectSafe}>
                    {t('clean.selectSafe')}
                  </Button>
                  <Button variant="ghost" onClick={s.selectAll}>
                    {t('clean.selectAll')}
                  </Button>
                  <Button variant="ghost" onClick={s.selectNone}>
                    {t('clean.selectNone')}
                  </Button>
                </div>
              </div>

              <ResultsTable
                items={items}
                selected={s.selected}
                onToggle={s.toggleItem}
                onExclude={(id) => void s.excludeItem(id)}
                allState={allState}
                onToggleAll={(on) => {
                  const next = new Set(s.selected);
                  for (const i of items) {
                    if (on) next.add(i.id);
                    else next.delete(i.id);
                  }
                  useClean.setState({ selected: next });
                }}
              />

              <div className="sticky bottom-0 flex flex-wrap items-center justify-between gap-3 rounded-[var(--radius-card)] border border-border bg-surface px-5 py-3 shadow-lg">
                <div className="text-sm">
                  <p className="font-medium">
                    {t('clean.selected', { count: totals.count, size: formatBytes(totals.logicalBytes, locale) })}
                  </p>
                  <p className="text-xs text-muted">{t('clean.afterCleanupNote')}</p>
                </div>
                <Button variant="primary" disabled={totals.count === 0} onClick={() => void s.openPreview(dryRunDefault)}>
                  {t('clean.reviewSelected')}
                </Button>
              </div>
            </>
          )}

          <SkippedSummary />
        </div>
      )}

      <CleanupDialogs />
    </>
  );
}

function Stat({ label, value }: { label: string; value: string }) {
  return (
    <div>
      <dt className="text-xs text-muted">{label}</dt>
      <dd className="mt-0.5 text-base font-semibold tabular-nums">{value}</dd>
    </div>
  );
}

function SkippedSummary() {
  const { t } = useTranslation();
  const scan = useClean((s) => s.scan);
  if (!scan) return null;
  const totals = SKIP_KEYS.map((k) => ({ k, n: scan.rules.reduce((sum, r) => sum + (r.skipped[k] ?? 0), 0) })).filter((x) => x.n > 0);
  if (totals.length === 0) return null;
  return (
    <Card>
      <CardTitle>{t('clean.locationsSkipped')}</CardTitle>
      <div className="flex flex-wrap gap-2">
        {totals.map(({ k, n }) => (
          <Badge key={k}>
            {t(SKIP_I18N[k])}: {n}
          </Badge>
        ))}
      </div>
    </Card>
  );
}
