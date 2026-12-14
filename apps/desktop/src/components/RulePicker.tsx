import {
  AppWindow,
  Bug,
  ChevronDown,
  ChevronRight,
  FileClock,
  Globe,
  Image as ImageIcon,
  Layers,
  Search,
  ScanSearch,
  ShieldCheck,
  TriangleAlert,
  Trash2,
  Wrench,
  type LucideIcon,
} from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Button, Checkbox, ErrorBanner, Input } from './ui';
import { api, type RuleInfo } from '../lib/api';
import { friendlyApps } from '../lib/appNames';
import { cn } from '../lib/cn';
import { toAppError, type AppError } from '../lib/errors';
import { useErrorText } from '../lib/useError';

const CATEGORY_ICON: Record<string, LucideIcon> = {
  user_temp: Trash2,
  app_cache: AppWindow,
  browser_cache: Globe,
  thumbnail_cache: ImageIcon,
  logs: FileClock,
  crash_dumps: Bug,
  install_leftovers: Wrench,
};

/** Pure helper: which rules start out ticked (supported, found on this PC, SAFE by default). */
export function initialSelection(rules: RuleInfo[]): Set<string> {
  return new Set(rules.filter((r) => r.supported && r.detected && r.defaultSelected).map((r) => r.id));
}

/** A rule can be ticked only when it exists on this PC. */
export const isSelectable = (r: RuleInfo) => r.supported && r.detected;

function RiskMark({ risk }: { risk: RuleInfo['risk'] }) {
  const { t } = useTranslation();
  if (risk === 'SAFE') {
    return (
      <span className="inline-flex items-center gap-1 text-[13px] text-success">
        <ShieldCheck className="size-4" aria-hidden />
        {t('risk.SAFE')}
      </span>
    );
  }
  return (
    <span className="inline-flex items-center gap-1 text-[13px] text-warning">
      <TriangleAlert className="size-4" aria-hidden />
      {t(`risk.${risk}`)}
    </span>
  );
}

export function RulePicker({ onScan, onCancel }: { onScan: (ids: string[]) => void; onCancel?: () => void }) {
  const { t } = useTranslation();
  const errText = useErrorText();
  const [rules, setRules] = useState<RuleInfo[] | null>(null);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [error, setError] = useState<AppError | null>(null);
  const [category, setCategory] = useState('all');
  const [query, setQuery] = useState('');
  const [open, setOpen] = useState<Set<string>>(new Set());
  const [collapsed, setCollapsed] = useState<Set<string>>(new Set());

  useEffect(() => {
    api
      .rulesInfo()
      .then((r) => {
        setRules(r);
        setSelected(initialSelection(r));
      })
      .catch((e) => setError(toAppError(e)));
  }, []);

  const supported = useMemo(() => (rules ?? []).filter((r) => r.supported), [rules]);
  const name = (r: RuleInfo) => t(`rules.${r.id}`, { defaultValue: r.name });
  const categories = useMemo(() => {
    const m = new Map<string, number>();
    for (const r of supported) m.set(r.category, (m.get(r.category) ?? 0) + 1);
    return [...m.entries()];
  }, [supported]);

  const visible = useMemo(() => {
    const q = query.trim().toLowerCase();
    return supported.filter((r) => (category === 'all' || r.category === category) && (!q || name(r).toLowerCase().includes(q)));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [supported, category, query, t]);

  const groups = useMemo(() => {
    const by = new Map<string, RuleInfo[]>();
    for (const r of visible) by.set(r.category, [...(by.get(r.category) ?? []), r]);
    return [...by.entries()];
  }, [visible]);

  const toggle = (id: string) =>
    setSelected((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  const toggleGroup = (list: RuleInfo[], on: boolean) =>
    setSelected((prev) => {
      const next = new Set(prev);
      for (const r of list.filter(isSelectable)) {
        if (on) next.add(r.id);
        else next.delete(r.id);
      }
      return next;
    });
  const flip = (set: Set<string>, id: string) => {
    const n = new Set(set);
    if (n.has(id)) n.delete(id);
    else n.add(id);
    return n;
  };

  const chosen = supported.filter((r) => selected.has(r.id));
  const reviewCount = chosen.filter((r) => r.risk !== 'SAFE').length;
  const running = [...new Set(chosen.filter((r) => r.running).flatMap((r) => r.blockedBy))];
  const e = error ? errText(error) : null;

  const scanButton = (
    <Button variant="primary" className="h-11 w-full" disabled={chosen.length === 0} onClick={() => onScan(chosen.map((r) => r.id))}>
      <ScanSearch className="size-[18px]" aria-hidden />
      {t('custom.scanSelected')}
      <span className="num rounded-full bg-white/20 px-2 text-xs">{chosen.length}</span>
    </Button>
  );

  return (
    <div className="space-y-4">
      {e && <ErrorBanner message={e.message} detail={e.detail} onClose={() => setError(null)} />}

      <div className="flex flex-wrap items-center gap-2">
        <div className="relative">
          <Search className="pointer-events-none absolute left-3 top-1/2 size-4 -translate-y-1/2 text-muted" aria-hidden />
          <Input
            value={query}
            onChange={(ev) => setQuery(ev.target.value)}
            placeholder={t('custom.search')}
            aria-label={t('custom.search')}
            className="w-64 pl-9"
          />
        </div>
        <Button variant="ghost" onClick={() => setSelected(initialSelection(rules ?? []))}>
          {t('custom.selectSafe')}
        </Button>
        <Button variant="ghost" onClick={() => setSelected(new Set())}>
          {t('custom.reset')}
        </Button>
        {/* Narrow windows: the category panel becomes a compact filter. */}
        <select
          aria-label={t('custom.categories')}
          value={category}
          onChange={(ev) => setCategory(ev.target.value)}
          className="h-10 rounded-lg border border-border bg-surface px-3 text-sm lg:hidden"
        >
          <option value="all">{t('custom.allCategories')}</option>
          {categories.map(([c, n]) => (
            <option key={c} value={c}>
              {t(`category.${c}`, { defaultValue: c })} ({n})
            </option>
          ))}
        </select>
      </div>

      <div className="grid items-start gap-5 lg:grid-cols-[220px_minmax(0,1fr)] xl:grid-cols-[240px_minmax(0,1fr)_300px]">
        <aside aria-label={t('custom.categories')} className="sticky top-0 hidden rounded-xl border border-border bg-surface p-2 lg:block">
          {[['all', supported.length] as const, ...categories].map(([c, n]) => {
            const Icon = c === 'all' ? Layers : (CATEGORY_ICON[c] ?? Layers);
            return (
              <button
                key={c}
                type="button"
                onClick={() => setCategory(c)}
                aria-current={category === c}
                className={cn(
                  'flex h-11 w-full items-center gap-3 rounded-lg px-3 text-left text-sm transition-colors duration-150',
                  category === c ? 'bg-primary-soft font-semibold text-primary' : 'text-text-secondary hover:bg-hover hover:text-text',
                )}
              >
                <Icon className="size-[22px] shrink-0" aria-hidden />
                <span className="flex-1">{c === 'all' ? t('custom.allCategories') : t(`category.${c}`, { defaultValue: c })}</span>
                <span className="num text-xs text-muted">{n}</span>
              </button>
            );
          })}
        </aside>

        <section className="min-w-0 overflow-hidden rounded-xl border border-border bg-surface">
          {rules && groups.length === 0 && <p className="p-8 text-center text-sm text-muted">{t('custom.noResults')}</p>}
          {groups.map(([cat, list]) => {
            const usable = list.filter(isSelectable);
            const on = usable.filter((r) => selected.has(r.id)).length;
            const state: boolean | 'indeterminate' = usable.length > 0 && on === usable.length ? true : on === 0 ? false : 'indeterminate';
            const fold = collapsed.has(cat);
            const Icon = CATEGORY_ICON[cat] ?? Layers;
            return (
              <div key={cat} className="border-b border-border last:border-b-0">
                <div className="flex h-12 items-center gap-3 bg-surface-2 px-4">
                  <Checkbox
                    checked={state}
                    disabled={usable.length === 0}
                    onCheckedChange={() => toggleGroup(list, state !== true)}
                    label={t(`category.${cat}`, { defaultValue: cat })}
                  />
                  <button
                    type="button"
                    onClick={() => setCollapsed((s) => flip(s, cat))}
                    aria-expanded={!fold}
                    className="flex flex-1 items-center gap-2 text-left text-[15px] font-semibold"
                  >
                    <Icon className="size-5 text-muted" aria-hidden />
                    {t(`category.${cat}`, { defaultValue: cat })}
                    <span className="num text-xs font-normal text-muted">
                      {on}/{usable.length}
                    </span>
                    {fold ? <ChevronRight className="ml-auto size-4 text-muted" aria-hidden /> : <ChevronDown className="ml-auto size-4 text-muted" aria-hidden />}
                  </button>
                </div>
                {!fold && (
                  <ul className="divide-y divide-border">
                    {list.map((r) => {
                      const missing = !r.detected;
                      const expanded = open.has(r.id);
                      return (
                        <li key={r.id} className={cn(missing && 'opacity-70')}>
                          <div className="flex min-h-[60px] items-center gap-3 px-4 py-2">
                            <Checkbox checked={selected.has(r.id)} onCheckedChange={() => toggle(r.id)} label={name(r)} disabled={missing} />
                            <div className="min-w-0 flex-1">
                              <p className="truncate text-sm font-medium">{name(r)}</p>
                              <p className={cn('truncate text-[13px]', r.running ? 'text-warning' : 'text-muted')}>
                                {missing
                                  ? t('custom.notFound')
                                  : r.running
                                    ? t('custom.closeFirst', { apps: friendlyApps(r.blockedBy) })
                                    : t(`consequence.${r.consequence}`, { defaultValue: r.description })}
                              </p>
                            </div>
                            {!missing && <RiskMark risk={r.risk} />}
                            <button
                              type="button"
                              onClick={() => setOpen((s) => flip(s, r.id))}
                              aria-expanded={expanded}
                              aria-label={t('custom.details')}
                              title={t('custom.details')}
                              className="rounded-md p-1.5 text-muted transition-colors hover:bg-hover hover:text-text"
                            >
                              {expanded ? <ChevronDown className="size-4" aria-hidden /> : <ChevronRight className="size-4" aria-hidden />}
                            </button>
                          </div>
                          {expanded && (
                            <div className="bg-surface-2 px-4 py-3 pl-[52px] text-[13px] text-text-secondary">
                              <p>{r.description}</p>
                              <p className="font-path mt-1 text-muted">{r.id}</p>
                            </div>
                          )}
                        </li>
                      );
                    })}
                  </ul>
                )}
              </div>
            );
          })}
        </section>

        <aside aria-label={t('custom.summary')} className="sticky top-0 hidden space-y-4 rounded-xl border border-border bg-surface p-5 xl:block">
          <h2 className="text-base font-semibold">{t('custom.summary')}</h2>
          <p className="num text-3xl font-bold">{chosen.length}</p>
          <p className="-mt-3 text-[13px] text-muted">{t('custom.locationsSelected', { count: chosen.length })}</p>
          <dl className="space-y-2 text-sm">
            <div className="flex justify-between">
              <dt className="text-text-secondary">{t('risk.SAFE')}</dt>
              <dd className="num font-semibold">{chosen.length - reviewCount}</dd>
            </div>
            <div className="flex justify-between">
              <dt className="text-text-secondary">{t('risk.REVIEW_REQUIRED')}</dt>
              <dd className={cn('num font-semibold', reviewCount > 0 && 'text-warning')}>{reviewCount}</dd>
            </div>
          </dl>
          {running.length > 0 && (
            <p className="rounded-lg bg-warning/10 p-3 text-[13px] text-warning">{t('custom.closeFirst', { apps: friendlyApps(running) })}</p>
          )}
          <p className="flex gap-2 text-[13px] text-muted">
            <ShieldCheck className="size-4 shrink-0 text-success" aria-hidden />
            {t('custom.safetyNote')}
          </p>
          {scanButton}
          {onCancel && (
            <Button variant="ghost" className="w-full" onClick={onCancel}>
              {t('common.cancel')}
            </Button>
          )}
        </aside>
      </div>

      {/* Below the wide layout the summary becomes a bottom action bar. */}
      <div className="sticky bottom-0 -mx-6 flex items-center justify-between gap-3 border-t border-border bg-surface px-6 py-3 xl:hidden">
        <p className="text-sm font-medium">{t('custom.selectedCount', { count: chosen.length })}</p>
        <div className="w-60">{scanButton}</div>
      </div>
    </div>
  );
}
