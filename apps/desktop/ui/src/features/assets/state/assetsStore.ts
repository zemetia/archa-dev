import type {
  AssetEntry,
  AssetKind,
  Origin as AssetOrigin,
  AssetQuery,
  Sort as AssetSort,
  AssetUse,
  FolderNode,
} from '@archa/bindings';
import { create } from 'zustand';
import {
  assetUsage,
  importAsset,
  loadTree,
  makeFolder as mkdirAsset,
  moveAsset,
  pickFiles,
  queryAssets,
  removeAsset,
  renameAsset,
} from '../api/assetsApi';
import { toggleKind as toggleKindInList } from '../logic/filters';
import { validateName } from '../logic/names';
import { applySelection } from '../logic/selection';
import { ancestorsOf } from '../logic/tree';
import type { SelectMode, ViewMode } from '../types';

export interface AssetsState {
  tree: FolderNode | null;
  folder: string;
  entries: AssetEntry[];
  text: string;
  kinds: AssetKind[];
  origin: AssetOrigin | null;
  sort: AssetSort;
  view: ViewMode;
  selected: string[];
  anchor: string | null;
  expanded: string[];
  loading: boolean;
  error: string | null;
  busy: boolean;
}

export interface AssetsActions {
  refresh(): Promise<void>;
  openFolder(path: string): Promise<void>;
  setText(text: string): Promise<void>;
  toggleKind(kind: AssetKind): Promise<void>;
  setOrigin(origin: AssetOrigin | null): Promise<void>;
  setSort(sort: AssetSort): Promise<void>;
  setView(view: ViewMode): void;
  toggleExpanded(path: string): void;
  select(path: string, mode: SelectMode): void;
  selectAll(): void;
  clearSelection(): void;
  importPaths(paths: string[]): Promise<void>;
  pickAndImport(): Promise<void>;
  makeFolder(name: string): Promise<void>;
  rename(path: string, newName: string): Promise<void>;
  moveTo(paths: string[], destFolder: string): Promise<void>;
  removePaths(paths: string[]): Promise<void>;
  usageOf(paths: string[]): Promise<AssetUse[]>;
}

export type AssetsStore = AssetsState & AssetsActions;

let refreshSeq = 0;

function messageOf(err: unknown): string {
  if (err instanceof Error && err.message.trim().length > 0) return err.message;
  if (typeof err === 'string' && err.trim().length > 0) return err;
  return 'Unexpected asset error';
}

function replaceRenamedPath(current: string, oldPath: string, newPath: string): string {
  if (current === oldPath) return newPath;
  if (current.startsWith(`${oldPath}/`)) {
    return `${newPath}${current.slice(oldPath.length)}`;
  }
  return current;
}

function mergeExpanded(existing: string[], extra: string[]): string[] {
  const next = new Set(existing);
  for (const item of extra) next.add(item);
  return Array.from(next);
}

function buildQuery(state: AssetsState): AssetQuery {
  const trimmed = state.text.trim();
  const isSearch = trimmed.length > 0;
  return {
    folder: isSearch ? '' : state.folder,
    // The library root shows every file, so "all assets" is one click away.
    recursive: isSearch || state.folder === '',
    text: trimmed,
    filter: {
      kinds: state.kinds,
      origin: state.origin,
    },
    sort: state.sort,
  };
}

export const useAssetsStore = create<AssetsStore>((set, get) => ({
  tree: null,
  folder: '',
  entries: [],
  text: '',
  kinds: [],
  origin: null,
  sort: 'nameAsc',
  view: 'grid',
  selected: [],
  anchor: null,
  expanded: [''],
  loading: false,
  error: null,
  busy: false,

  async refresh(): Promise<void> {
    refreshSeq += 1;
    const seq = refreshSeq;
    set({ loading: true, error: null });
    const query = buildQuery(get());
    try {
      const [tree, entries] = await Promise.all([loadTree(), queryAssets(query)]);
      if (seq !== refreshSeq) return;
      set({ tree, entries, loading: false });
    } catch (err) {
      if (seq !== refreshSeq) return;
      set({ loading: false, error: messageOf(err) });
    }
  },

  async openFolder(path: string): Promise<void> {
    const ancestors = ancestorsOf(path);
    set((state) => ({
      folder: path,
      selected: [],
      anchor: null,
      expanded: mergeExpanded(state.expanded, ancestors),
    }));
    await get().refresh();
  },

  async setText(text: string): Promise<void> {
    set({ text });
    await get().refresh();
  },

  async toggleKind(kind: AssetKind): Promise<void> {
    set((state) => ({ kinds: toggleKindInList(state.kinds, kind) }));
    await get().refresh();
  },

  async setOrigin(origin: AssetOrigin | null): Promise<void> {
    set({ origin });
    await get().refresh();
  },

  async setSort(sort: AssetSort): Promise<void> {
    set({ sort });
    await get().refresh();
  },

  setView(view: ViewMode): void {
    set({ view });
  },

  toggleExpanded(path: string): void {
    set((state) => {
      const exists = state.expanded.includes(path);
      return {
        expanded: exists
          ? state.expanded.filter((item) => item !== path)
          : [...state.expanded, path],
      };
    });
  },

  select(path: string, mode: SelectMode): void {
    set((state) => {
      const ordered = state.entries.map((entry) => entry.path);
      const next = applySelection(state.selected, path, mode, ordered, state.anchor);
      return { selected: next.selected, anchor: next.anchor };
    });
  },

  selectAll(): void {
    set((state) => {
      const all = state.entries.map((entry) => entry.path);
      return { selected: all, anchor: all[0] ?? null };
    });
  },

  clearSelection(): void {
    set({ selected: [], anchor: null });
  },

  async importPaths(paths: string[]): Promise<void> {
    if (paths.length === 0) return;
    set({ busy: true, error: null });
    const targetFolder = get().folder;
    const imported: string[] = [];
    const errors: string[] = [];

    for (const sourcePath of paths) {
      try {
        const entry = await importAsset(sourcePath, targetFolder || undefined);
        imported.push(entry.path);
      } catch (err) {
        errors.push(messageOf(err));
      }
    }

    await get().refresh();
    set((state) => ({
      busy: false,
      selected: imported.length > 0 ? imported : state.selected,
      anchor: imported.length > 0 ? (imported[0] ?? null) : state.anchor,
      error: errors.length > 0 ? errors.join('\n') : state.error,
    }));
  },

  async pickAndImport(): Promise<void> {
    try {
      const paths = await pickFiles();
      if (paths.length === 0) return;
      await get().importPaths(paths);
    } catch (err) {
      set({ error: messageOf(err) });
    }
  },

  async makeFolder(name: string): Promise<void> {
    const validation = validateName(name);
    if (validation !== null) {
      set({ error: validation });
      return;
    }
    const trimmed = name.trim();
    const currentFolder = get().folder;
    const target = currentFolder ? `${currentFolder}/${trimmed}` : trimmed;
    set({ busy: true, error: null });
    try {
      await mkdirAsset(target);
      await get().refresh();
      set({ busy: false });
    } catch (err) {
      set({ busy: false, error: messageOf(err) });
    }
  },

  async rename(path: string, newName: string): Promise<void> {
    const validation = validateName(newName);
    if (validation !== null) {
      set({ error: validation });
      return;
    }
    const trimmed = newName.trim();
    set({ busy: true, error: null });
    try {
      const newPath = await renameAsset(path, trimmed);
      set((state) => ({
        folder: replaceRenamedPath(state.folder, path, newPath),
        selected: state.selected.map((item) => replaceRenamedPath(item, path, newPath)),
        anchor: state.anchor ? replaceRenamedPath(state.anchor, path, newPath) : null,
        expanded: state.expanded.map((item) => replaceRenamedPath(item, path, newPath)),
      }));
      await get().refresh();
      set({ busy: false });
    } catch (err) {
      set({ busy: false, error: messageOf(err) });
    }
  },

  async moveTo(paths: string[], destFolder: string): Promise<void> {
    if (paths.length === 0) return;
    set({ busy: true, error: null });
    const errors: string[] = [];
    for (const path of paths) {
      try {
        await moveAsset(path, destFolder);
      } catch (err) {
        errors.push(messageOf(err));
      }
    }
    await get().refresh();
    set((state) => ({
      busy: false,
      selected: [],
      anchor: null,
      error: errors.length > 0 ? errors.join('\n') : state.error,
    }));
  },

  async removePaths(paths: string[]): Promise<void> {
    if (paths.length === 0) return;
    set({ busy: true, error: null });
    const errors: string[] = [];
    for (const path of paths) {
      try {
        await removeAsset(path);
      } catch (err) {
        errors.push(messageOf(err));
      }
    }
    await get().refresh();
    set((state) => ({
      busy: false,
      selected: [],
      anchor: null,
      error: errors.length > 0 ? errors.join('\n') : state.error,
    }));
  },

  async usageOf(paths: string[]): Promise<AssetUse[]> {
    if (paths.length === 0) return [];
    const seen = new Set<string>();
    const combined: AssetUse[] = [];
    try {
      for (const path of paths) {
        const uses = await assetUsage(path);
        for (const use of uses) {
          if (!seen.has(use.videoId)) {
            seen.add(use.videoId);
            combined.push(use);
          }
        }
      }
      return combined;
    } catch (err) {
      set({ error: messageOf(err) });
      return [];
    }
  },
}));
