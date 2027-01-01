import type { Origin as AssetOrigin, Sort as AssetSort } from '@archa/bindings';
import { FolderPlus, LayoutGrid, List, Search, Upload } from 'lucide-react';
import { useEffect, useState } from 'react';
import { KIND_CHIPS, SORT_OPTIONS } from '../logic/filters';
import { useAssetsStore } from '../state/assetsStore';
import { cn } from './cn';

export interface AssetToolbarProps {
  onNewFolder: () => void;
}

const ORIGIN_OPTIONS: ReadonlyArray<{ value: '' | AssetOrigin; label: string }> = [
  { value: '', label: 'All origins' },
  { value: 'imported', label: 'Imported' },
  { value: 'downloaded', label: 'Downloaded' },
  { value: 'ai-generated', label: 'AI generated' },
  { value: 'exported', label: 'Exported' },
];

export function AssetToolbar({ onNewFolder }: AssetToolbarProps) {
  const text = useAssetsStore((s) => s.text);
  const kinds = useAssetsStore((s) => s.kinds);
  const origin = useAssetsStore((s) => s.origin);
  const sort = useAssetsStore((s) => s.sort);
  const view = useAssetsStore((s) => s.view);
  const busy = useAssetsStore((s) => s.busy);
  const setText = useAssetsStore((s) => s.setText);
  const toggleKind = useAssetsStore((s) => s.toggleKind);
  const setOrigin = useAssetsStore((s) => s.setOrigin);
  const setSort = useAssetsStore((s) => s.setSort);
  const setView = useAssetsStore((s) => s.setView);
  const pickAndImport = useAssetsStore((s) => s.pickAndImport);

  const [draft, setDraft] = useState(text);

  useEffect(() => {
    setDraft(text);
  }, [text]);

  useEffect(() => {
    if (draft === text) return;
    const timer = window.setTimeout(() => {
      void setText(draft);
    }, 250);
    return () => window.clearTimeout(timer);
  }, [draft, setText, text]);

  return (
    <header className="flex shrink-0 flex-col gap-2 border-b border-line bg-panel p-2">
      <div className="flex flex-wrap items-center gap-1.5">
        <label className="relative flex min-w-36 flex-1 items-center">
          <Search
            className="pointer-events-none absolute left-2 h-3.5 w-3.5 text-fg-muted"
            aria-hidden="true"
          />
          <input
            type="search"
            value={draft}
            placeholder="Search assets…"
            aria-label="Search assets"
            onChange={(e) => setDraft(e.target.value)}
            className="h-7 w-full rounded-lg border border-line bg-panel-2 pl-7 pr-2 text-[11px] text-fg outline-none focus:border-accent"
          />
        </label>

        <select
          value={origin ?? ''}
          aria-label="Filter by origin"
          onChange={(e) => {
            const val = e.target.value as '' | AssetOrigin;
            void setOrigin(val === '' ? null : val);
          }}
          className="h-7 rounded-lg border border-line bg-panel-2 px-2 text-[11px] text-fg outline-none focus:border-accent"
        >
          {ORIGIN_OPTIONS.map((opt) => (
            <option key={opt.value || 'all'} value={opt.value}>
              {opt.label}
            </option>
          ))}
        </select>

        <select
          value={sort}
          aria-label="Sort assets"
          onChange={(e) => void setSort(e.target.value as AssetSort)}
          className="h-7 rounded-lg border border-line bg-panel-2 px-2 text-[11px] text-fg outline-none focus:border-accent"
        >
          {SORT_OPTIONS.map((opt) => (
            <option key={opt.value} value={opt.value}>
              {opt.label}
            </option>
          ))}
        </select>

        <fieldset
          aria-label="View mode"
          className="m-0 flex items-center rounded-lg border border-line bg-panel-2 p-0.5"
        >
          <button
            type="button"
            aria-label="Grid view"
            aria-pressed={view === 'grid'}
            title="Grid view"
            onClick={() => setView('grid')}
            className={cn(
              'flex h-6 w-6 items-center justify-center rounded-md transition-colors',
              view === 'grid'
                ? 'bg-accent text-white'
                : 'text-fg-muted hover:bg-panel-3 hover:text-fg',
            )}
          >
            <LayoutGrid className="h-3.5 w-3.5" aria-hidden="true" />
          </button>
          <button
            type="button"
            aria-label="List view"
            aria-pressed={view === 'list'}
            title="List view"
            onClick={() => setView('list')}
            className={cn(
              'flex h-6 w-6 items-center justify-center rounded-md transition-colors',
              view === 'list'
                ? 'bg-accent text-white'
                : 'text-fg-muted hover:bg-panel-3 hover:text-fg',
            )}
          >
            <List className="h-3.5 w-3.5" aria-hidden="true" />
          </button>
        </fieldset>

        <button
          type="button"
          disabled={busy}
          onClick={() => void pickAndImport()}
          className="flex h-7 items-center gap-1 rounded-lg bg-accent px-2.5 text-[11px] font-medium text-white transition-opacity hover:opacity-90 disabled:pointer-events-none disabled:opacity-40"
        >
          <Upload className="h-3.5 w-3.5" aria-hidden="true" />
          <span>Import</span>
        </button>

        <button
          type="button"
          disabled={busy}
          onClick={onNewFolder}
          className="flex h-7 items-center gap-1 rounded-lg border border-line bg-panel-2 px-2.5 text-[11px] text-fg transition-colors hover:bg-panel-3 disabled:pointer-events-none disabled:opacity-40"
        >
          <FolderPlus className="h-3.5 w-3.5" aria-hidden="true" />
          <span>New folder</span>
        </button>
      </div>

      <fieldset
        aria-label="Filter by kind"
        className="m-0 flex flex-wrap items-center gap-1 border-0 p-0"
      >
        {KIND_CHIPS.map((chip) => {
          const active = kinds.includes(chip.kind);
          return (
            <button
              key={chip.kind}
              type="button"
              aria-pressed={active}
              onClick={() => void toggleKind(chip.kind)}
              className={cn(
                'h-6 rounded-full border px-2 text-[10px] font-medium transition-colors',
                active
                  ? 'border-accent bg-accent/20 text-fg'
                  : 'border-line bg-panel-2 text-fg-muted hover:bg-panel-3 hover:text-fg',
              )}
            >
              {chip.label}
            </button>
          );
        })}
      </fieldset>
    </header>
  );
}
