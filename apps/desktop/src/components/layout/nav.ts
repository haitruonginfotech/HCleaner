import {
  Copy,
  Gauge,
  HardDrive,
  HeartPulse,
  History,
  LayoutDashboard,
  PackageCheck,
  PackageX,
  Power,
  Rocket,
  SlidersHorizontal,
  Sparkles,
  Ban,
  Info,
  Settings as SettingsIcon,
  type LucideIcon,
} from 'lucide-react';

export interface NavItem {
  to: string;
  key: string;
  icon: LucideIcon;
}

export interface NavGroup {
  key: string;
  items: NavItem[];
}

/** Only implemented features are listed; unfinished ones stay hidden. */
export const NAV_GROUPS: NavGroup[] = [
  {
    key: 'nav.group.overview',
    items: [
      { to: '/', key: 'nav.dashboard', icon: LayoutDashboard },
      { to: '/health', key: 'nav.healthCheck', icon: HeartPulse },
    ],
  },
  {
    key: 'nav.group.clean',
    items: [
      { to: '/quick-clean', key: 'nav.quickClean', icon: Sparkles },
      { to: '/custom-clean', key: 'nav.customClean', icon: SlidersHorizontal },
    ],
  },
  { key: 'nav.group.storage', items: [{ to: '/duplicates', key: 'nav.duplicateFinder', icon: Copy }] },
  {
    key: 'nav.group.tools',
    items: [
      { to: '/uninstaller', key: 'nav.uninstaller', icon: PackageX },
      { to: '/startup', key: 'nav.startup', icon: Power },
      { to: '/software-updater', key: 'nav.softwareUpdater', icon: PackageCheck },
      { to: '/speed-up', key: 'nav.speedUp', icon: Rocket },
      { to: '/optimizer', key: 'nav.optimizer', icon: Gauge },
      { to: '/driver-updater', key: 'nav.driverUpdater', icon: HardDrive },
    ],
  },
  {
    key: 'nav.group.system',
    items: [
      { to: '/history', key: 'nav.history', icon: History },
      { to: '/exclusions', key: 'nav.exclusions', icon: Ban },
    ],
  },
];

export const BOTTOM_NAV: NavItem[] = [
  { to: '/settings', key: 'nav.settings', icon: SettingsIcon },
  { to: '/about', key: 'nav.about', icon: Info },
];

/** Route → i18n key of its sidebar group (shown as the breadcrumb in the header). */
export const ROUTE_GROUPS: Record<string, string> = Object.fromEntries(
  NAV_GROUPS.flatMap((g) => g.items.map((i) => [i.to, g.key])),
);

/** Route → i18n key of the page title shown in the header. */
export const ROUTE_TITLES: Record<string, string> = Object.fromEntries(
  [...NAV_GROUPS.flatMap((g) => g.items), ...BOTTOM_NAV].map((i) => [i.to, i.key]),
);
