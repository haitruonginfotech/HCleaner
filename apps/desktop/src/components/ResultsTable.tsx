import { useVirtualizer } from '@tanstack/react-virtual';
import { Ban, FolderOpen } from 'lucide-react';
import { useRef } from 'react';
import { useTranslation } from 'react-i18next';
import { api, type ScanItem } from '../lib/api';
import { baseName, formatBytes, formatDate, formatNumber } from '../lib/format';
import { Badge, Checkbox, IconButton } from './ui';

const COLS = 'grid-cols-[32px_minmax(0,1fr)_150px_96px_90px_60px_132px_72px]';
const ROW_H = 56;

export function RiskBadge({ risk }: { risk: ScanItem['risk'] }) {
  const { t } = useTranslation();
  const tone = risk === 'SAFE' ? 'success' : risk === 'REVIEW_REQUIRED' ? 'warning' : 'danger';
  return (
    <Badge tone={tone} title={risk === 'PROTECTED' ? undefined : t(`risk.${risk}_hint`)}>
      {t(`risk.${risk}`)}
    </Badge>
  );
}

export function ResultsTable({
  items,
  selected,
  onToggle,
  onExclude,
  allState,
  onToggleAll,
}: {
  items: ScanItem[];
  selected: Set<string>;
  onToggle: (id: string) => void;
  onExclude: (id: string) => void;
  allState: boolean | 'indeterminate';
  onToggleAll: (on: boolean) => void;
}) {
  const { t, i18n } = useTranslation();
  const locale = i18n.language;
  const parentRef = useRef<HTMLDivElement>(null);
  const virt = useVirtualizer({
    count: items.length,
    getScrollElement: () => parentRef.current,
    estimateSize: () => ROW_H,
    overscan: 8,
  });

  return (
    <div className="overflow-hidden rounded-[var(--radius-card)] border border-border bg-surface">
      <div className={`grid ${COLS} items-center gap-3 border-b border-border bg-surface-2 px-4 py-2 text-xs font-medium text-muted`}>
        <Checkbox checked={allState} onCheckedChange={onToggleAll} label={t('clean.selectAll')} />
        <span>{t('clean.colName')}</span>
        <span>{t('clean.colLocation')}</span>
        <span>{t('clean.colRisk')}</span>
        <span className="text-right">{t('clean.colSize')}</span>
        <span className="text-right">{t('clean.colFiles')}</span>
        <span>{t('clean.colModified')}</span>
        <span />
      </div>
      <div ref={parentRef} className="h-[min(52vh,520px)] overflow-y-auto" role="list">
        <div style={{ height: virt.getTotalSize(), position: 'relative' }}>
          {virt.getVirtualItems().map((v) => {
            const it = items[v.index];
            const checked = selected.has(it.id);
            return (
              <div
                key={it.id}
                role="listitem"
                className={`absolute left-0 grid w-full ${COLS} items-center gap-3 border-b border-border px-4 text-sm ${checked ? 'bg-primary/5' : ''}`}
                style={{ top: 0, height: ROW_H, transform: `translateY(${v.start}px)` }}
              >
                <Checkbox checked={checked} onCheckedChange={() => onToggle(it.id)} label={baseName(it.path)} />
                <div className="min-w-0">
                  <p className="truncate font-medium" title={it.path}>
                    {baseName(it.path)}
                  </p>
                  <p className="truncate text-xs text-muted" title={it.path}>
                    {it.path}
                  </p>
                </div>
                <span className="truncate text-muted" title={t(`consequence.${it.consequence}`)}>
                  {t(`rules.${it.ruleId}`, { defaultValue: it.ruleId })}
                </span>
                <RiskBadge risk={it.risk} />
                <span className="text-right tabular-nums">{formatBytes(it.logicalBytes, locale)}</span>
                <span className="text-right tabular-nums text-muted">{formatNumber(it.fileCount, locale)}</span>
                <span className="text-xs text-muted">{formatDate(it.modifiedUnix, locale)}</span>
                <div className="flex justify-end">
                  <IconButton label={t('clean.openLocation')} onClick={() => void api.reveal(it.id).catch(() => undefined)}>
                    <FolderOpen className="size-4" />
                  </IconButton>
                  <IconButton label={t('clean.excludeItem')} onClick={() => onExclude(it.id)}>
                    <Ban className="size-4" />
                  </IconButton>
                </div>
              </div>
            );
          })}
        </div>
      </div>
    </div>
  );
}
