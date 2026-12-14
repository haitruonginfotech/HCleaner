import { create } from 'zustand';
import { api, onDupProgress, type DupFolder, type DupProgress, type DupResult } from '../lib/api';
import { keepFirstInEveryGroup, pruneCopies, toggleCopy } from '../lib/duplicates';
import { toAppError, type AppError } from '../lib/errors';

export type DupPhase = 'idle' | 'scanning' | 'ready';

interface DupState {
  folders: DupFolder[];
  chosen: Set<string>;
  minSizeBytes: number;
  phase: DupPhase;
  progress: DupProgress | null;
  result: DupResult | null;
  selected: Set<string>;
  error: AppError | null;

  init: () => Promise<void>;
  toggleFolder: (id: string) => void;
  addFolder: () => Promise<void>;
  removeFolder: (id: string) => Promise<void>;
  setMinSize: (bytes: number) => void;
  scan: () => Promise<void>;
  refresh: () => Promise<void>;
  toggleFile: (id: string) => void;
  keepOldest: () => void;
  clearSelection: () => void;
  clearError: () => void;
}

export const useDuplicates = create<DupState>((set, get) => ({
  folders: [],
  chosen: new Set(),
  minSizeBytes: 1024 * 1024,
  phase: 'idle',
  progress: null,
  result: null,
  selected: new Set(),
  error: null,

  init: async () => {
    try {
      const folders = await api.dupFolders();
      set((s) => ({
        folders,
        chosen: new Set([...s.chosen].filter((id) => folders.some((f) => f.id === id))),
      }));
      if (!get().result) {
        const last = await api.lastDuplicates();
        if (last) set({ result: last, phase: 'ready' });
      }
    } catch (e) {
      set({ error: toAppError(e) });
    }
  },

  toggleFolder: (id) =>
    set((s) => {
      const chosen = new Set(s.chosen);
      if (chosen.has(id)) chosen.delete(id);
      else chosen.add(id);
      return { chosen };
    }),

  addFolder: async () => {
    try {
      const f = await api.addDupFolder();
      if (!f) return;
      const folders = await api.dupFolders();
      set((s) => ({ folders, chosen: new Set(s.chosen).add(f.id), error: null }));
    } catch (e) {
      set({ error: toAppError(e) });
    }
  },

  removeFolder: async (id) => {
    await api.removeDupFolder(id).catch(() => undefined);
    const folders = await api.dupFolders().catch(() => get().folders);
    set((s) => ({ folders, chosen: new Set([...s.chosen].filter((x) => x !== id)) }));
  },

  setMinSize: (minSizeBytes) => set({ minSizeBytes }),

  scan: async () => {
    const { chosen, minSizeBytes } = get();
    if (get().phase === 'scanning' || chosen.size === 0) return;
    set({ phase: 'scanning', progress: null, error: null, selected: new Set() });
    const unlisten = await onDupProgress((p) => set({ progress: p }));
    try {
      const result = await api.startDuplicateScan([...chosen], minSizeBytes);
      set({ result, phase: 'ready', selected: new Set() });
    } catch (e) {
      set({ phase: get().result ? 'ready' : 'idle', error: toAppError(e) });
    } finally {
      unlisten();
    }
  },

  /** Reloads the held result, e.g. after a cleanup removed copies. */
  refresh: async () => {
    const result = await api.lastDuplicates().catch(() => null);
    set((s) => ({
      result,
      phase: result ? 'ready' : 'idle',
      selected: pruneCopies(result?.groups ?? [], s.selected),
    }));
  },

  toggleFile: (id) => set((s) => ({ selected: toggleCopy(s.result?.groups ?? [], s.selected, id) })),
  keepOldest: () => set((s) => ({ selected: keepFirstInEveryGroup(s.result?.groups ?? []) })),
  clearSelection: () => set({ selected: new Set() }),
  clearError: () => set({ error: null }),
}));
