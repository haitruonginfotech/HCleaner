import { Cpu, Languages, MemoryStick, Monitor, Moon, Sun, type LucideIcon } from 'lucide-react';
import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useLocation } from 'react-router-dom';
import { api, type LiveUsage } from '../../lib/api';
import { cn } from '../../lib/cn';
import { formatBytes, percent } from '../../lib/format';
import { resolveLanguage } from '../../i18n';
import { useSettings } from '../../store/settings';
import { Menu } from '../ui/Menu';
import { ROUTE_GROUPS, ROUTE_TITLES } from './nav';

function Metric({ icon: Icon, label, value, title }: { icon: LucideIcon; label: string; value: number | null; title?: string }) {
  const v = value === null ? null : Math.min(100, Math.max(0, Math.round(value)));
  const hot = v !== null && v >= 90;
  const warm = v !== null && v >= 75;
  return (
    <div title={title} role="status" aria-label={`${label} ${v === null ? '' : `${v}%`}`} className="flex items-center gap-2 text-[13px]">
      <Icon className="size-[18px] text-muted" aria-hidden />
      <span className="font-medium text-text-secondary">{label}</span>
      <span className="h-1.5 w-12 overflow-hidden rounded-full bg-hover">
        <span
          className={cn('block h-full rounded-full transition-[width] duration-500', hot ? 'bg-danger' : warm ? 'bg-warning' : 'bg-primary')}
          style={{ width: `${v ?? 0}%` }}
        />
      </span>
      <span className="num w-9 text-right font-semibold">{v === null ? '–' : `${v}%`}</span>
    </div>
  );
}

/** Polls live CPU/RAM usage every 2 s; paused while the window is hidden. */
function useLiveUsage(): LiveUsage | null {
  const [usage, setUsage] = useState<LiveUsage | null>(null);
  useEffect(() => {
    let alive = true;
    const tick = () => {
      if (document.hidden) return;
      api
        .liveUsage()
        .then((u) => alive && setUsage(u))
        .catch(() => undefined);
    };
    tick();
    const id = window.setInterval(tick, 2000);
    return () => {
      alive = false;
      window.clearInterval(id);
    };
  }, []);
  return usage;
}

/** Page title on the left; CPU / RAM, theme menu and language menu on the right. */
export function TopBar() {
  const { t } = useTranslation();
  const { pathname } = useLocation();
  const theme = useSettings((s) => s.settings.theme);
  const language = useSettings((s) => s.settings.language);
  const update = useSettings((s) => s.update);
  const usage = useLiveUsage();
  const ramPct = usage ? percent(usage.ramUsedBytes, usage.ramTotalBytes) : null;
  const titleKey = ROUTE_TITLES[pathname] ?? 'nav.dashboard';
  const ThemeIcon = theme === 'dark' ? Moon : theme === 'light' ? Sun : Monitor;
  const lang = resolveLanguage(language);

  return (
    <header className="flex h-16 shrink-0 items-center justify-between gap-4 border-b border-border bg-surface px-6">
      <nav aria-label="Breadcrumb" className="flex min-w-0 items-center gap-2 text-sm">
        {ROUTE_GROUPS[pathname] && (
          <>
            <span className="text-muted">{t(ROUTE_GROUPS[pathname])}</span>
            <span className="text-muted" aria-hidden>
              /
            </span>
          </>
        )}
        <span className="truncate font-semibold">{t(titleKey)}</span>
      </nav>
      <div className="flex items-center gap-5">
        <Metric icon={Cpu} label="CPU" value={usage ? usage.cpuPercent : null} />
        <Metric
          icon={MemoryStick}
          label="RAM"
          value={ramPct}
          title={usage ? `${formatBytes(usage.ramUsedBytes)} / ${formatBytes(usage.ramTotalBytes)}` : undefined}
        />
        <span className="h-6 w-px bg-border" aria-hidden />
        <Menu
          label={t('topbar.theme')}
          value={theme}
          onChange={(v) => void update({ theme: v })}
          trigger={<ThemeIcon className="size-[18px]" aria-hidden />}
          options={[
            { value: 'light', label: t('topbar.light'), icon: <Sun className="size-4" aria-hidden /> },
            { value: 'dark', label: t('topbar.dark'), icon: <Moon className="size-4" aria-hidden /> },
            { value: 'system', label: t('topbar.system'), icon: <Monitor className="size-4" aria-hidden /> },
          ]}
        />
        <Menu
          label={t('topbar.language')}
          value={lang}
          onChange={(v) => void update({ language: v })}
          trigger={
            <>
              <Languages className="size-[18px]" aria-hidden />
              <span>{lang.toUpperCase()}</span>
            </>
          }
          options={[
            { value: 'vi', label: 'Tiếng Việt' },
            { value: 'en', label: 'English' },
          ]}
        />
      </div>
    </header>
  );
}
