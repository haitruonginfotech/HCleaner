import { create } from 'zustand';
import {
  api,
  onCleanupProgress,
  onScanProgress,
  type CleanupProgress,
  type CleanupResult,
  type Plan,
  type ScanProgress,
  type ScanResult,
} from '../lib/api';
import { toAppError, type AppError } from '../lib/errors';
import { defaultSelection, pruneSelection, setAll, toggle } from '../lib/selection';

export type Phase = 'idle' | 'scanning' | 'ready';
export type DialogState = 'none' | 'preview' | 'running' | 'result';

interface CleanState {
  phase: Phase;
  scan: ScanResult | null;
  progress: ScanProgress | null;
  selected: Set<string>;
  error: AppError | null;
  dialog: DialogState;
  plan: Plan | null;
  planLoading: boolean;
  dryRun: boolean;
  cleanupProgress: CleanupProgress | null;
  result: CleanupResult | null;
  /** Rules chosen for the last scan; `null` means all of them (Quick Clean). */
  scanRuleIds: string[] | null;

  restore: () => Promise<void>;
  startScan: (ruleIds?: string[]) => Promise<void>;
  cancel: () => Promise<void>;
  toggleItem: (id: string) => void;
  selectSafe: () => void;
  selectAll: () => void;
  selectNone: () => void;
  excludeItem: (id: string) => Promise<void>;
  openPreview: (dryRun: boolean) => Promise<void>;
  setDryRun: (dryRun: boolean) => Promise<void>;
  confirm: () => Promise<void>;
  closeDialog: () => Promise<void>;
  clearError: () => void;
}

export const useClean = create<CleanState>((set, get) => ({
  phase: 'idle',
  scan: null,
  progress: null,
  selected: new Set(),
  error: null,
  dialog: 'none',
  plan: null,
  planLoading: false,
  dryRun: false,
  cleanupProgress: null,
  result: null,
  scanRuleIds: null,

  restore: async () => {
    if (get().scan || get().phase === 'scanning') return;
    try {
      const last = await api.lastScan();
      if (last) set({ scan: last, phase: 'ready', selected: defaultSelection(last.items) });
    } catch {
      /* nothing to restore */
    }
  },

  startScan: async (ruleIds) => {
    if (get().phase === 'scanning') return;
    set({ phase: 'scanning', progress: null, error: null, result: null, scanRuleIds: ruleIds ?? null });
    const unlisten = await onScanProgress((p) => set({ progress: p }));
    try {
      const scan = await api.startScan(ruleIds);
      set({ scan, phase: 'ready', selected: defaultSelection(scan.items) });
    } catch (e) {
      set({ phase: get().scan ? 'ready' : 'idle', error: toAppError(e) });
    } finally {
      unlisten();
    }
  },

  cancel: async () => {
    await api.cancel().catch(() => undefined);
  },

  toggleItem: (id) => set((s) => ({ selected: toggle(s.selected, id) })),
  selectSafe: () => set((s) => ({ selected: setAll(s.scan?.items ?? [], true, 'SAFE') })),
  selectAll: () => set((s) => ({ selected: setAll(s.scan?.items ?? [], true) })),
  selectNone: () => set({ selected: new Set() }),

  excludeItem: async (id) => {
    try {
      await api.excludeItems([id]);
      const scan = await api.lastScan();
      set((s) => ({ scan, selected: pruneSelection(scan?.items ?? [], s.selected), error: null }));
    } catch (e) {
      set({ error: toAppError(e) });
    }
  },

  openPreview: async (dryRun) => {
    const ids = [...get().selected];
    set({ dialog: 'preview', planLoading: true, dryRun, plan: null, error: null });
    try {
      const plan = await api.preview(ids, dryRun);
      set({ plan, planLoading: false });
    } catch (e) {
      set({ dialog: 'none', planLoading: false, error: toAppError(e) });
    }
  },

  setDryRun: async (dryRun) => {
    const old = get().plan;
    if (old) await api.discardPlan(old.planId).catch(() => undefined);
    await get().openPreview(dryRun);
  },

  confirm: async () => {
    const plan = get().plan;
    if (!plan) return;
    set({ dialog: 'running', cleanupProgress: { done: 0, total: plan.totalItems, recycledBytes: 0 } });
    const unlisten = await onCleanupProgress((p) => set({ cleanupProgress: p }));
    try {
      const result = await api.execute(plan.planId, plan.token);
      const scan = await api.lastScan();
      set((s) => ({
        result,
        dialog: 'result',
        plan: null,
        scan,
        phase: scan ? 'ready' : 'idle',
        selected: pruneSelection(scan?.items ?? [], s.selected),
      }));
    } catch (e) {
      set({ dialog: 'none', plan: null, error: toAppError(e) });
    } finally {
      unlisten();
    }
  },

  closeDialog: async () => {
    const plan = get().plan;
    if (plan && get().dialog === 'preview') await api.discardPlan(plan.planId).catch(() => undefined);
    set({ dialog: 'none', plan: null });
  },

  clearError: () => set({ error: null }),
}));
