import { FolderOpen, FolderPlus, LoaderCircle, ScanSearch, X } from 'lucide-react';
import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { CleanupDialogs } from '../components/CleanupDialogs';
import { Badge, Button, Card, CardTitle, Checkbox, ErrorBanner, IconButton, IndeterminateBar, PageHeader, Progress, Select } from '../components/ui';
import { api, type DupGroup } from '../lib/api';
import { copySummary, wouldRemoveAll } from '../lib/duplicates';
import { baseName, formatBytes, formatDate, formatDuration, formatNumber } from '../lib/format';
import { useErrorText } from '../lib/useError';
import { useClean } from '../store/clean';
import { useDuplicates } from '../store/duplicates';
import { useSettings } from '../store/settings';

const MIN_SIZES = [
  { key: 'size100k', bytes: 100 * 1024 },
  { key: 'size1m', bytes: 1024 * 1024 },
  { key: 'size10m', bytes: 10 * 1024 * 1024 },
  { key: 'size100m', bytes: 100 * 1024 * 1024 },
] as const;
const PAGE = 50;
const SKIP_KEYS = ['tooSmall', 'excluded', 'protected', 'reparsePoint', 'cloudPlaceholder', 'unreadable'] as const;

export function Duplicates() {
  const { t, i18n } = useTranslation();
  const locale = i18n.language;
  const errText = useErrorText();
  const s = useDuplicates();
  const dryRunDefault = useSettings((x) => x.settings.dryRunByDefault);
  const dialog = useClean((c) => c.dialog);
  const [shown, setShown] = useState(PAGE);
  const [wasOpen, setWasOpen] = useState(false);

  useEffect(() => {
    void s.init();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // After a cleanup dialog closes, copies may have been recycled: reload what is left.
  useEffect(() => {
    if (dialog !== 'none') setWasOpen(true);
    else if (wasOpen) {
      setWasOpen(false);
      void s.refresh();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [dialog]);

  const groups = s.result?.groups ?? [];
  const totals = copySummary(groups, s.selected);
  const err = s.error ? errText(s.error) : null;
  const scanning = s.phase === 'scanning';
  const p = s.progress;

  const review = () => {
    useClean.setState({ selected: new Set(s.selected) });
    void useClean.getState().openPreview(dryRunDefault);
  };

  return (
    <>
      <PageHeader title={t('dup.title')} subtitle={t('dup.subtitle')} />
      {err && (
        <div className="mb-4">
          <ErrorBanner message={err.message} detail={err.detail} onClose={s.clearError} />
        </div>
      )}

      <div className="space-y-4">
        <Card>
          <CardTitle
            right={
              <Button onClick={() => void s.addFolder()} disabled={scanning}>
                <FolderPlus className="size-4" aria-hidden />
                {t('dup.addFolder')}
              </Button>
            }
          >
            {t('dup.folders')}
          </CardTitle>
          {s.folders.length === 0 ? (
            <p className="text-sm text-muted">{t('dup.noFolders')}</p>
          ) : (
            <ul className="divide-y divide-border">
              {s.folders.map((f) => (
                <li key={f.id} className="flex items-center gap-3 py-2 text-sm">
                  <Checkbox checked={s.chosen.has(f.id)} onCheckedChange={() => s.toggleFolder(f.id)} label={f.name} disabled={scanning} />
                  <div className="min-w-0 flex-1">
                    <p className="font-medium">{f.name}</p>
                    <p className="truncate text-xs text-muted" title={f.path}>
                      {f.path}
                    </p>
                  </div>
                  {!f.known && (
                    <IconButton label={t('dup.removeFolder')} onClick={() => void s.removeFolder(f.id)} disabled={scanning}>
                      <X className="size-4" />
                    </IconButton>
                  )}
                </li>
              ))}
            </ul>
          )}
          <div className="mt-4 flex flex-wrap items-center gap-3">
            <label className="flex items-center gap-2 text-sm">
              {t('dup.minSize')}
              <Select value={String(s.minSizeBytes)} onChange={(e) => s.setMinSize(Number(e.target.value))} disabled={scanning}>
                {MIN_SIZES.map((m) => (
                  <option key={m.key} value={m.bytes}>
                    {t(`dup.${m.key}`)}
                  </option>
                ))}
              </Select>
            </label>
            <Button variant="primary" disabled={scanning || s.chosen.size === 0} onClick={() => void s.scan()}>
              <ScanSearch className="size-4" aria-hidden />
              {s.result ? t('dup.rescan') : t('dup.scan')}
            </Button>
            <p className="text-xs text-muted">{t('dup.safetyNote')}</p>
          </div>
        </Card>

        {scanning && (
          <Card>
            <div className="flex items-center justify-between gap-3">
              <div className="flex items-center gap-2 text-sm font-medium">
                <LoaderCircle className="size-4 animate-spin" aria-hidden />
                {p?.phase === 'hashing' ? t('dup.hashing') : t('dup.listing')}
              </div>
              <Button onClick={() => void api.cancel()}>{t('clean.cancelScan')}</Button>
            </div>
            <div className="mt-4">
              {p?.phase === 'hashing' && p.toHash > 0 ? (
                <Progress value={(p.hashed / p.toHash) * 100} label={t('dup.hashProgress', { done: p.hashed, total: p.toHash })} />
              ) : (
                <IndeterminateBar />
              )}
            </div>
            <p className="mt-3 text-xs text-muted">{t('dup.examined', { count: p?.filesExamined ?? 0 })}</p>
          </Card>
        )}

        {s.result && !scanning && (
          <>
            {s.result.cancelled && <p className="rounded-lg bg-warning/10 px-4 py-2 text-sm text-warning">{t('clean.cancelled')}</p>}
            <div className="flex flex-wrap items-center gap-x-6 gap-y-2 text-sm">
              <span className="font-semibold">{t('dup.summaryGroups', { count: s.result.groupCount, files: formatNumber(s.result.fileCount, locale) })}</span>
              <span className="text-primary">{t('dup.summaryWasted', { size: formatBytes(s.result.wastedBytes, locale) })}</span>
              <span className="text-muted">{t('clean.duration', { time: formatDuration(s.result.durationMs) })}</span>
            </div>

            {groups.length === 0 ? (
              <Card className="text-center text-sm text-muted">{t('dup.empty')}</Card>
            ) : (
              <>
                <div className="flex flex-wrap items-center gap-2">
                  <Button onClick={s.keepOldest}>{t('dup.keepOldest')}</Button>
                  <Button variant="ghost" onClick={s.clearSelection}>
                    {t('clean.selectNone')}
                  </Button>
                  <p className="text-xs text-muted">{t('dup.keepNote')}</p>
                </div>
                {groups.slice(0, shown).map((g) => (
                  <GroupCard key={g.id} group={g} selected={s.selected} onToggle={s.toggleFile} locale={locale} />
                ))}
                {groups.length > shown && (
                  <div className="text-center">
                    <Button onClick={() => setShown((n) => n + PAGE)}>{t('dup.showMore', { count: groups.length - shown })}</Button>
                  </div>
                )}
                <div className="sticky bottom-0 flex flex-wrap items-center justify-between gap-3 rounded-[var(--radius-card)] border border-border bg-surface px-5 py-3 shadow-lg">
                  <div className="text-sm">
                    <p className="font-medium">{t('clean.selected', { count: totals.count, size: formatBytes(totals.bytes, locale) })}</p>
                    <p className="text-xs text-muted">{t('dup.afterNote')}</p>
                  </div>
                  <Button variant="primary" disabled={totals.count === 0} onClick={review}>
                    {t('clean.reviewSelected')}
                  </Button>
                </div>
              </>
            )}

            <SkippedSummary skipped={s.result.skipped} />
          </>
        )}
      </div>
      <CleanupDialogs />
    </>
  );
}

function GroupCard({
  group,
  selected,
  onToggle,
  locale,
}: {
  group: DupGroup;
  selected: Set<string>;
  onToggle: (id: string) => void;
  locale: string;
}) {
  const { t } = useTranslation();
  return (
    <Card>
      <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
        <p className="text-sm font-semibold">
          {baseName(group.files[0]?.path ?? '')} · {formatBytes(group.size, locale)}
        </p>
        <span className="text-xs text-muted">{t('dup.groupWasted', { count: group.files.length, size: formatBytes(group.wastedBytes, locale) })}</span>
      </div>
      <ul className="divide-y divide-border">
        {group.files.map((f) => {
          const checked = selected.has(f.id);
          const blocked = wouldRemoveAll(group, selected, f.id);
          return (
            <li key={f.id} className={`flex items-center gap-3 py-2 text-sm ${checked ? 'bg-primary/5' : ''}`}>
              <Checkbox checked={checked} onCheckedChange={() => onToggle(f.id)} label={t('dup.selectFile', { name: baseName(f.path) })} disabled={blocked} />
              <div className="min-w-0 flex-1">
                <p className="truncate" title={f.path}>
                  {f.path}
                </p>
                <p className="text-xs text-muted">{formatDate(f.modifiedUnix, locale)}</p>
              </div>
              {!checked && <Badge tone="success">{t('dup.kept')}</Badge>}
              <IconButton label={t('clean.openLocation')} onClick={() => void api.reveal(f.id).catch(() => undefined)}>
                <FolderOpen className="size-4" />
              </IconButton>
            </li>
          );
        })}
      </ul>
    </Card>
  );
}

function SkippedSummary({ skipped }: { skipped: Record<string, number> }) {
  const { t } = useTranslation();
  const items = SKIP_KEYS.filter((k) => (skipped[k] ?? 0) > 0);
  if (items.length === 0) return null;
  return (
    <Card>
      <CardTitle>{t('clean.locationsSkipped')}</CardTitle>
      <div className="flex flex-wrap gap-2">
        {items.map((k) => (
          <Badge key={k}>
            {t(`dup.skipped_${k}`)}: {skipped[k]}
          </Badge>
        ))}
      </div>
    </Card>
  );
}
