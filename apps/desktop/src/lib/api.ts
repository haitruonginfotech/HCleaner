// Typed bridge to the Rust backend. The UI never sends file paths for removal: it only
// sends ids that the backend generated during the last scan.
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

export type Risk = 'SAFE' | 'REVIEW_REQUIRED' | 'PROTECTED';

export interface SystemOverview {
  computerName: string | null;
  osName: string | null;
  osVersion: string | null;
  osBuild: string | null;
  cpuModel: string | null;
  cpuLogicalCores: number;
  ramTotalBytes: number;
}
export interface LiveUsage {
  cpuPercent: number;
  ramUsedBytes: number;
  ramTotalBytes: number;
}
export interface DiskInfo {
  name: string;
  mountPoint: string;
  fileSystem: string;
  kind: 'ssd' | 'hdd' | 'unknown';
  removable: boolean;
  totalBytes: number;
  availableBytes: number;
  usedBytes: number;
}
export interface CleanupRecord {
  id: string;
  startedUnix: number;
  durationMs: number;
  dryRun: boolean;
  cancelled: boolean;
  recycledItems: number;
  recycledBytes: number;
  recycledFiles: number;
  wouldRecycleItems: number;
  wouldRecycleBytes: number;
  skippedItems: number;
  failedItems: number;
  cancelledItems: number;
}
export interface CleanupItemRecord {
  ruleId: string;
  displayPath: string;
  logicalBytes: number;
  fileCount: number;
  outcome: ItemOutcome;
  detail: string | null;
}
export interface ExclusionRecord {
  path: string;
  kind: 'file' | 'folder';
  createdUnix: number;
}
export type HealthStatus = 'ok' | 'info' | 'warning' | 'critical';
export interface HealthItem {
  id: 'disk_space' | 'disk_type' | 'memory' | 'uptime' | 'reclaimable' | 'last_cleanup';
  status: HealthStatus;
  percent: number | null;
  bytes: number | null;
  bytesTotal: number | null;
  days: number | null;
  drive: string | null;
  action: 'quick_clean' | 'restart' | null;
}
export interface HealthReport {
  score: number;
  checks: HealthItem[];
  generatedUnix: number;
}
export interface DashboardData {
  system: SystemOverview;
  disks: DiskInfo[];
  lastScanUnix: number | null;
  lastCleanup: CleanupRecord | null;
  estimatedReclaimable: { logicalBytes: number; basedOnScanUnix: number } | null;
  recentCleanups: CleanupRecord[];
}
export interface ScanItem {
  id: string;
  ruleId: string;
  category: string;
  application: string;
  path: string;
  isDir: boolean;
  logicalBytes: number;
  sizeOnDisk: number;
  fileCount: number;
  modifiedUnix: number;
  risk: Risk;
  selectedByDefault: boolean;
  regenerates: boolean;
  consequence: string;
}
export interface RuleInfo {
  id: string;
  name: string;
  application: string;
  description: string;
  category: string;
  risk: Risk;
  defaultSelected: boolean;
  regenerates: boolean;
  consequence: string;
  supported: boolean;
  detected: boolean;
  blockedBy: string[];
  running: boolean;
}
export interface DupFolder {
  id: string;
  name: string;
  path: string;
  known: boolean;
}
export interface DupFile {
  id: string;
  path: string;
  modifiedUnix: number;
}
export interface DupGroup {
  id: string;
  size: number;
  wastedBytes: number;
  files: DupFile[];
}
export interface DupResult {
  sessionId: string;
  startedUnix: number;
  durationMs: number;
  cancelled: boolean;
  filesExamined: number;
  groupCount: number;
  fileCount: number;
  wastedBytes: number;
  groups: DupGroup[];
  skipped: Record<string, number>;
}
export interface DupProgress {
  phase: 'listing' | 'hashing';
  filesExamined: number;
  hashed: number;
  toHash: number;
}
export interface StartupEntry {
  id: string;
  source: 'run_user' | 'run_machine' | 'folder_user' | 'folder_common';
  name: string;
  command: string;
  enabled: boolean;
  canToggle: boolean;
}
export interface InstalledApp {
  id: string;
  name: string;
  version: string;
  publisher: string;
  installDate: string;
  sizeBytes: number;
  scope: string;
  installDateEstimated: boolean;
  location: string;
  sizeMeasurable: boolean;
  runCount: number | null;
  lastUsed: string | null;
}
export interface AppIcon {
  id: string;
  pngBase64: string;
}
export interface DriverItem {
  id: string;
  name: string;
  category: string;
  manufacturer: string;
  installedVersion: string;
  installedDate: string;
  newVersion: string;
  newDate: string;
}
export interface DriverScan {
  outdated: DriverItem[];
  current: DriverItem[];
  ignored: DriverItem[];
  scannedAt: number;
  updateCheckOk: boolean;
}
export interface AppSize {
  id: string;
  sizeBytes: number;
  complete: boolean;
}
export interface UninstalledApp {
  id: string;
  name: string;
  version: string;
  publisher: string;
  startedAt: number;
  expiresAt: number;
  status: 'finished' | 'still_installed';
  leftoverPath: string;
  leftoverBytes: number;
}
export interface SpeedUp {
  processes: { name: string; memoryBytes: number; count: number }[];
  startupEnabled: number;
  memoryUsedBytes: number;
  memoryTotalBytes: number;
  uptimeDays: number;
}
export interface AppUpdate {
  id: string;
  name: string;
  version: string;
  available: string;
}
export interface RuleSummary {
  ruleId: string;
  name: string;
  status: string;
  items: number;
  logicalBytes: number;
  sizeOnDisk: number;
  skipped: Record<string, number>;
}
export interface ScanWarning {
  ruleId: string;
  code: string;
  path: string | null;
}
export interface ScanResult {
  sessionId: string;
  startedUnix: number;
  durationMs: number;
  cancelled: boolean;
  entriesExamined: number;
  items: ScanItem[];
  rules: RuleSummary[];
  warnings: ScanWarning[];
  totals: { items: number; logicalBytes: number; sizeOnDisk: number; estimatedReclaimableBytes: number };
}
export interface ScanProgress {
  entriesExamined: number;
  itemsFound: number;
  bytesFound: number;
  rulesDone: number;
  rulesTotal: number;
}
export interface PlanItem {
  id: string;
  ruleId: string;
  path: string;
  isDir: boolean;
  logicalBytes: number;
  sizeOnDisk: number;
  fileCount: number;
  risk: Risk;
  regenerates: boolean;
  consequence: string;
}
export interface Plan {
  planId: string;
  token: string;
  dryRun: boolean;
  createdUnix: number;
  items: PlanItem[];
  totalItems: number;
  totalFiles: number;
  logicalBytes: number;
  sizeOnDisk: number;
  regenerableBytes: number;
  reviewRequiredItems: number;
}
export type ItemOutcome = 'recycled' | 'would_recycle' | 'skipped' | 'failed' | 'cancelled';
export interface ItemResult {
  itemId: string;
  ruleId: string;
  path: string;
  logicalBytes: number;
  fileCount: number;
  outcome: ItemOutcome;
  reason: string | null;
  detail: string | null;
}
export interface CleanupResult {
  planId: string;
  dryRun: boolean;
  startedUnix: number;
  durationMs: number;
  cancelled: boolean;
  recycledItems: number;
  recycledBytes: number;
  recycledFiles: number;
  wouldRecycleItems: number;
  wouldRecycleBytes: number;
  skippedItems: number;
  failedItems: number;
  cancelledItems: number;
  items: ItemResult[];
  freeSpace: { root: string; before: number | null; after: number | null }[];
}
export interface CleanupProgress {
  done: number;
  total: number;
  recycledBytes: number;
}
export interface Settings {
  language: 'system' | 'en' | 'vi';
  theme: 'system' | 'light' | 'dark';
  performanceProfile: 'eco' | 'balanced' | 'performance';
  minFileAgeDays: number;
  minFileSizeBytes: number;
  dryRunByDefault: boolean;
  historyRetentionDays: number;
  checkUpdatesOnStart: boolean;
  sidebarCollapsed: boolean;
}
export interface AppInfo {
  name: string;
  publisher: string;
  version: string;
  repository: string;
  dataDir: string;
  databaseRecovered: boolean;
}

export const api = {
  appInfo: () => invoke<AppInfo>('app_info'),
  dashboard: () => invoke<DashboardData>('dashboard'),
  healthCheck: () => invoke<HealthReport>('health_check'),
  liveUsage: () => invoke<LiveUsage>('live_usage'),
  rulesInfo: () => invoke<RuleInfo[]>('rules_info'),
  startScan: (ruleIds?: string[]) => invoke<ScanResult>('start_scan', { ruleIds: ruleIds ?? null }),
  dupFolders: () => invoke<DupFolder[]>('dup_folders'),
  addDupFolder: () => invoke<DupFolder | null>('add_dup_folder'),
  removeDupFolder: (id: string) => invoke<void>('remove_dup_folder', { id }),
  startDuplicateScan: (folderIds: string[], minSizeBytes: number) =>
    invoke<DupResult>('start_duplicate_scan', { folderIds, minSizeBytes }),
  lastDuplicates: () => invoke<DupResult | null>('last_duplicates'),
  startupEntries: () => invoke<StartupEntry[]>('startup_entries'),
  setStartupEnabled: (id: string, enabled: boolean) => invoke<StartupEntry[]>('set_startup_enabled', { id, enabled }),
  installedApps: () => invoke<InstalledApp[]>('installed_apps'),
  startUninstall: (id: string) => invoke<void>('start_uninstall', { id }),
  appIcons: (ids: string[]) => invoke<AppIcon[]>('app_icons', { ids }),
  scanDrivers: () => invoke<DriverScan>('scan_drivers'),
  ignoreDriver: (id: string) => invoke<void>('ignore_driver', { id }),
  unignoreDriver: (id: string) => invoke<void>('unignore_driver', { id }),
  measureAppSizes: () => invoke<AppSize[]>('measure_app_sizes'),
  recentlyUninstalled: () => invoke<UninstalledApp[]>('recently_uninstalled'),
  forgetUninstalled: (id: string) => invoke<void>('forget_uninstalled', { id }),
  speedupReport: () => invoke<SpeedUp>('speedup_report'),
  openWindowsPage: (code: string) => invoke<void>('open_windows_page', { code }),
  softwareUpdates: () => invoke<AppUpdate[]>('software_updates'),
  startSoftwareUpdate: (id: string) => invoke<void>('start_software_update', { id }),
  cancel: () => invoke<void>('cancel_operation'),
  lastScan: () => invoke<ScanResult | null>('last_scan_result'),
  preview: (selectedIds: string[], dryRun: boolean) =>
    invoke<Plan>('preview_cleanup', { selectedIds, dryRun }),
  discardPlan: (planId: string) => invoke<void>('discard_plan', { planId }),
  execute: (planId: string, token: string) =>
    invoke<CleanupResult>('execute_cleanup', { planId, token }),
  reveal: (id: string) => invoke<void>('reveal_item', { id }),
  excludeItems: (ids: string[]) => invoke<string[]>('exclude_items', { ids }),
  exclusions: () => invoke<ExclusionRecord[]>('exclusions'),
  addExclusion: (path: string) => invoke<void>('add_exclusion', { path }),
  removeExclusion: (path: string) => invoke<void>('remove_exclusion', { path }),
  history: (limit: number, offset: number) =>
    invoke<CleanupRecord[]>('history', { limit, offset }),
  historyItems: (sessionId: string) =>
    invoke<CleanupItemRecord[]>('history_items', { sessionId }),
  clearHistory: () => invoke<void>('clear_history'),
  getSettings: () => invoke<Settings>('get_settings'),
  saveSettings: (settings: Settings) => invoke<Settings>('save_settings', { settings }),
  resetSettings: () => invoke<Settings>('reset_settings'),
};

export function onScanProgress(cb: (p: ScanProgress) => void): Promise<UnlistenFn> {
  return listen<ScanProgress>('scan-progress', (e) => cb(e.payload));
}
export function onDupProgress(cb: (p: DupProgress) => void): Promise<UnlistenFn> {
  return listen<DupProgress>('dup-progress', (e) => cb(e.payload));
}
export function onCleanupProgress(cb: (p: CleanupProgress) => void): Promise<UnlistenFn> {
  return listen<CleanupProgress>('cleanup-progress', (e) => cb(e.payload));
}
