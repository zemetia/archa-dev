import type { AssetUse } from '@archa/bindings';
import { X } from 'lucide-react';
import { useCallback, useEffect, useMemo, useState } from 'react';
import { showInFolder } from '../api/assetsApi';
import { useDropImport } from '../hooks/useDropImport';
import { validateName } from '../logic/names';
import { useAssetsStore } from '../state/assetsStore';
import type { AssetEntry } from '../types';
import { AssetGrid } from './AssetGrid';
import { AssetList } from './AssetList';
import { AssetMenu } from './AssetMenu';
import { AssetToolbar } from './AssetToolbar';
import { fileName } from './assetIcons';
import { Breadcrumbs } from './Breadcrumbs';
import { ConfirmDelete } from './ConfirmDelete';
import { DetailsPane } from './DetailsPane';
import { FolderTree } from './FolderTree';
import { NamePrompt } from './NamePrompt';

export interface AssetsPanelProps {
  /** Called by the "Use in scene" button for a selected image asset. */
  onUse?: (entry: AssetEntry) => void;
  /** Called by "Show in folder" with the absolute file path. */
  onShowInFolder?: (absPath: string) => void;
  /** Called by "Copy path"; falls back to navigator.clipboard.writeText. */
  onCopyText?: (text: string) => void;
}

type PromptState =
  { kind: 'newFolder' } | { kind: 'rename'; entry: AssetEntry } | { kind: 'move'; paths: string[] };

interface MenuState {
  entry: AssetEntry;
  x: number;
  y: number;
}

interface DeleteState {
  paths: string[];
  usage: AssetUse[];
}

function validateFolderPath(value: string): string | null {
  const trimmed = value.trim();
  if (trimmed === '') return null;
  for (const segment of trimmed.split('/')) {
    const err = validateName(segment);
    if (err) return err;
  }
  return null;
}

export function AssetsPanel({ onUse, onShowInFolder, onCopyText }: AssetsPanelProps) {
  useDropImport();
  const entries = useAssetsStore((s) => s.entries);
  const folder = useAssetsStore((s) => s.folder);
  const view = useAssetsStore((s) => s.view);
  const selected = useAssetsStore((s) => s.selected);
  const loading = useAssetsStore((s) => s.loading);
  const error = useAssetsStore((s) => s.error);
  const refresh = useAssetsStore((s) => s.refresh);
  const makeFolder = useAssetsStore((s) => s.makeFolder);
  const rename = useAssetsStore((s) => s.rename);
  const moveTo = useAssetsStore((s) => s.moveTo);
  const removePaths = useAssetsStore((s) => s.removePaths);
  const usageOf = useAssetsStore((s) => s.usageOf);

  const [prompt, setPrompt] = useState<PromptState | null>(null);
  const [menu, setMenu] = useState<MenuState | null>(null);
  const [confirmDelete, setConfirmDelete] = useState<DeleteState | null>(null);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const singleSelected = useMemo(() => {
    if (selected.length !== 1) return null;
    return entries.find((item) => item.path === selected[0]) ?? null;
  }, [entries, selected]);

  const handleDeleteRequest = useCallback(
    (paths: string[]) => {
      if (paths.length === 0) return;
      void usageOf(paths).then((usage) => {
        setConfirmDelete({ paths, usage });
      });
    },
    [usageOf],
  );

  const handleCopy = useCallback(
    (text: string) => {
      if (onCopyText) {
        onCopyText(text);
        return;
      }
      void navigator.clipboard?.writeText(text);
    },
    [onCopyText],
  );

  const handleContextMenu = useCallback((entry: AssetEntry, x: number, y: number) => {
    setMenu({ entry, x, y });
  }, []);

  const canUseMenuTarget = Boolean(
    onUse &&
      menu &&
      menu.entry.kind === 'image' &&
      (selected.length <= 1 || (selected.length === 1 && selected[0] === menu.entry.path)),
  );

  return (
    <div className="flex h-full min-h-0 flex-col bg-panel text-fg">
      <AssetToolbar onNewFolder={() => setPrompt({ kind: 'newFolder' })} />

      {error && (
        <div
          role="alert"
          className="flex shrink-0 items-center justify-between gap-2 border-b border-red-500/40 bg-red-500/10 px-2.5 py-1.5 text-[11px] text-red-300"
        >
          <span className="min-w-0 flex-1 whitespace-pre-wrap break-words">{error}</span>
          <button
            type="button"
            aria-label="Dismiss error"
            onClick={() => void refresh()}
            className="flex h-5 w-5 shrink-0 items-center justify-center rounded hover:bg-red-500/20"
          >
            <X className="h-3.5 w-3.5" aria-hidden="true" />
          </button>
        </div>
      )}

      <div className="flex min-h-0 flex-1">
        <FolderTree />
        <div className="flex min-w-0 flex-1 flex-col">
          <Breadcrumbs />
          {loading && entries.length === 0 ? (
            <div className="flex flex-1 items-center justify-center p-4 text-[11px] text-fg-muted">
              Loading...
            </div>
          ) : entries.length === 0 ? (
            <div className="flex flex-1 items-center justify-center p-4 text-center text-[11px] text-fg-muted">
              No assets here. Import files or ask the agent to add some.
            </div>
          ) : view === 'grid' ? (
            <AssetGrid
              onDeleteRequest={handleDeleteRequest}
              onContextMenuRequest={handleContextMenu}
            />
          ) : (
            <AssetList
              onDeleteRequest={handleDeleteRequest}
              onContextMenuRequest={handleContextMenu}
            />
          )}
          {singleSelected && <DetailsPane entry={singleSelected} onUse={onUse} />}
        </div>
      </div>

      {menu && (
        <AssetMenu
          x={menu.x}
          y={menu.y}
          target={menu.entry}
          selectedPaths={selected}
          canUse={canUseMenuTarget}
          onRename={(entry) => setPrompt({ kind: 'rename', entry })}
          onMoveTo={(paths) => setPrompt({ kind: 'move', paths })}
          onDelete={handleDeleteRequest}
          onShowInFolder={onShowInFolder ?? ((abs) => void showInFolder(abs))}
          onCopy={handleCopy}
          onUse={onUse}
          onClose={() => setMenu(null)}
        />
      )}

      {prompt?.kind === 'newFolder' && (
        <NamePrompt
          title="New folder"
          placeholder="Folder name"
          confirmLabel="Create"
          validate={validateName}
          onSubmit={(name) => {
            setPrompt(null);
            void makeFolder(name);
          }}
          onCancel={() => setPrompt(null)}
        />
      )}

      {prompt?.kind === 'rename' && (
        <NamePrompt
          title="Rename asset"
          initial={fileName(prompt.entry.path)}
          confirmLabel="Rename"
          validate={validateName}
          onSubmit={(name) => {
            const targetPath = prompt.entry.path;
            setPrompt(null);
            void rename(targetPath, name);
          }}
          onCancel={() => setPrompt(null)}
        />
      )}

      {prompt?.kind === 'move' && (
        <NamePrompt
          title="Move to folder"
          initial={folder}
          placeholder="Folder path (empty for root)"
          confirmLabel="Move"
          validate={validateFolderPath}
          onSubmit={(dest) => {
            const paths = prompt.paths;
            setPrompt(null);
            void moveTo(paths, dest);
          }}
          onCancel={() => setPrompt(null)}
        />
      )}

      {confirmDelete && (
        <ConfirmDelete
          paths={confirmDelete.paths}
          usage={confirmDelete.usage}
          onConfirm={() => {
            const paths = confirmDelete.paths;
            setConfirmDelete(null);
            void removePaths(paths);
          }}
          onCancel={() => setConfirmDelete(null)}
        />
      )}
    </div>
  );
}
