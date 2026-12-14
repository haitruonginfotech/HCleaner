import { PanelLeftClose, PanelLeftOpen } from 'lucide-react';
import { useEffect, useState, type ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { NavLink } from 'react-router-dom';
import { api } from '../../lib/api';
import { cn } from '../../lib/cn';
import { useSettings } from '../../store/settings';
import { Mascot } from '../Mascot';
import { BOTTOM_NAV, NAV_GROUPS, type NavItem } from './nav';
import { TopBar } from './TopBar';

export function Shell({ children }: { children: ReactNode }) {
  const { t } = useTranslation();
  const collapsed = useSettings((s) => s.settings.sidebarCollapsed);
  const update = useSettings((s) => s.update);
  const [version, setVersion] = useState<string | null>(null);

  useEffect(() => {
    api
      .appInfo()
      .then((i) => setVersion(i.version))
      .catch(() => undefined);
  }, []);

  const navLink = ({ to, key, icon: Icon }: NavItem) => (
    <NavLink
      key={to}
      to={to}
      end={to === '/'}
      title={collapsed ? t(key) : undefined}
      aria-label={t(key)}
      className={({ isActive }) =>
        cn(
          'relative flex h-10 items-center gap-3 rounded-lg px-3 text-sm font-medium transition-colors duration-150',
          collapsed && 'justify-center px-0',
          isActive ? 'bg-primary-soft font-semibold text-primary' : 'text-text-secondary hover:bg-hover hover:text-text',
        )
      }
    >
      {({ isActive }) => (
        <>
          {isActive && <span className="absolute left-0 top-2 bottom-2 w-[3px] rounded-r bg-primary" aria-hidden />}
          <Icon className="size-5 shrink-0" aria-hidden />
          {!collapsed && <span>{t(key)}</span>}
        </>
      )}
    </NavLink>
  );

  return (
    <div className="flex h-full">
      <nav
        aria-label="Main"
        className={cn(
          'flex shrink-0 flex-col border-r border-border bg-sidebar transition-[width] duration-200',
          collapsed ? 'w-[72px]' : 'w-[248px]',
        )}
      >
        <div className={cn('flex h-[72px] items-center gap-3 px-4', collapsed && 'justify-center px-0')}>
          <Mascot size={44} />
          {!collapsed && (
            <div className="min-w-0 leading-tight">
              <p className="text-xl font-bold tracking-tight">{t('app.name')}</p>
              {version && <p className="num text-xs text-muted">v{version}</p>}
            </div>
          )}
        </div>

        <div className="flex-1 overflow-y-auto overflow-x-hidden px-3 pb-2">
          {NAV_GROUPS.map((g) => (
            <div key={g.key} className="mt-3 first:mt-0">
              {collapsed ? (
                <div className="mx-3 mb-1 h-px bg-border" aria-hidden />
              ) : (
                <p className="px-3 pb-1 pt-2 text-xs font-semibold uppercase tracking-wide text-muted">{t(g.key)}</p>
              )}
              <ul className="space-y-0.5">
                {g.items.map((i) => (
                  <li key={i.to}>{navLink(i)}</li>
                ))}
              </ul>
            </div>
          ))}
        </div>

        <div className="space-y-0.5 border-t border-border px-3 py-2">
          {BOTTOM_NAV.map(navLink)}
          <button
            type="button"
            onClick={() => void update({ sidebarCollapsed: !collapsed })}
            aria-label={collapsed ? t('nav.expand') : t('nav.collapse')}
            title={collapsed ? t('nav.expand') : t('nav.collapse')}
            className={cn(
              'flex h-10 w-full items-center gap-3 rounded-lg px-3 text-sm font-medium text-text-secondary transition-colors hover:bg-hover hover:text-text',
              collapsed && 'justify-center px-0',
            )}
          >
            {collapsed ? <PanelLeftOpen className="size-5" aria-hidden /> : <PanelLeftClose className="size-5" aria-hidden />}
            {!collapsed && <span>{t('nav.collapse')}</span>}
          </button>
        </div>
      </nav>

      <div className="flex min-w-0 flex-1 flex-col">
        <TopBar />
        <main className="min-w-0 flex-1 overflow-y-auto">
          <div className="w-full p-6 xl:p-8">{children}</div>
        </main>
      </div>
    </div>
  );
}
