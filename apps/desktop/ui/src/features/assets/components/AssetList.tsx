import {
  type DragEvent,
  type KeyboardEvent,
  type MouseEvent,
  useEffect,
  useMemo,
  useRef,
  useState,
} from 'react';
import { formatBytes, formatDate, kindLabel, originLabel } from '../logic/format';
import { visibleRange } from '../logic/virtual';
import { useAssetsStore } from '../state/assetsStore';
import type { AssetEntry, SelectMode } from '../types';
import { ASSET_DRAG_TYPE, fileName, kindIcon } from './assetIcons';
import { cn } from './cn';

const ROW_HEIGHT = 32;

export interface AssetListProps {
  onDeleteRequest: (paths: string[]) => void;
  onContextMenuRequest: (entry: AssetEntry, x: number, y: number) => void;
}

function selectModeFromEvent(event: MouseEvent): SelectMode {
  if (event.shiftKey) return 'range';
  if (event.ctrlKey || event.metaKey) return 'toggle';
  return 'single';
}

export function AssetList({ onDeleteRequest, onContextMenuRequest }: AssetListProps) {
  const entries = useAssetsStore((s) => s.entries);
  const selected = useAssetsStore((s) => s.selected);
  const select = useAssetsStore((s) => s.select);
  const selectAll = useAssetsStore((s) => s.selectAll);

  const containerRef = useRef<HTMLElement | null>(null);
  const [scrollTop, setScrollTop] = useState(0);
  const [viewportHeight, setViewportHeight] = useState(320);

  useEffect(() => {
    const el = containerRef.current;
    if (!el || typeof ResizeObserver === 'undefined') return;
    const observer = new ResizeObserver((items) => {
      const rect = items[0]?.contentRect;
      if (rect) setViewportHeight(rect.height);
    });
    observer.observe(el);
    return () => observer.disconnect();
  }, []);

  const selectedSet = useMemo(() => new Set(selected), [selected]);
  const range = visibleRange(scrollTop, viewportHeight, ROW_HEIGHT, entries.length);
  const visibleEntries = entries.slice(range.start, range.end);

  const handleKeyDown = (event: KeyboardEvent<HTMLElement>) => {
    if (event.key === 'Delete' && selected.length > 0) {
      event.preventDefault();
      onDeleteRequest(selected);
    } else if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'a') {
      event.preventDefault();
      selectAll();
    }
  };

  const handleDragStart = (event: DragEvent<HTMLButtonElement>, entry: AssetEntry) => {
    const payload = selectedSet.has(entry.path) ? selected : [entry.path];
    event.dataTransfer.setData(ASSET_DRAG_TYPE, JSON.stringify(payload));
    event.dataTransfer.effectAllowed = 'copyMove';
  };

  return (
    <section
      ref={containerRef}
      aria-label="Asset list"
      onScroll={(e) => setScrollTop(e.currentTarget.scrollTop)}
      onKeyDown={handleKeyDown}
      className="flex-1 overflow-y-auto"
    >
      <div
        aria-hidden="true"
        className="sticky top-0 z-10 grid h-7 grid-cols-[minmax(140px,2fr)_72px_72px_124px_88px] items-center gap-2 border-b border-line bg-panel px-2.5 text-[10px] font-medium uppercase tracking-wide text-fg-muted"
      >
        <span>Name</span>
        <span>Kind</span>
        <span className="text-right">Size</span>
        <span>Date</span>
        <span>Origin</span>
      </div>
      <ul style={{ paddingTop: range.padTop, paddingBottom: range.padBottom }}>
        {visibleEntries.map((entry) => {
          const isSelected = selectedSet.has(entry.path);
          const Icon = kindIcon(entry.kind);
          const name = fileName(entry.path);
          return (
            <li key={entry.path}>
              <button
                type="button"
                draggable
                aria-pressed={isSelected}
                title={entry.path}
                onClick={(e) => select(entry.path, selectModeFromEvent(e))}
                onDragStart={(e) => handleDragStart(e, entry)}
                onContextMenu={(e) => {
                  e.preventDefault();
                  if (!selectedSet.has(entry.path)) select(entry.path, 'single');
                  onContextMenuRequest(entry, e.clientX, e.clientY);
                }}
                style={{ height: ROW_HEIGHT }}
                className={cn(
                  'grid w-full grid-cols-[minmax(140px,2fr)_72px_72px_124px_88px] items-center gap-2 border-b border-line/50 px-2.5 text-left text-[11px] transition-colors focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-accent',
                  isSelected
                    ? 'bg-accent/20 text-fg ring-1 ring-inset ring-accent'
                    : 'text-fg hover:bg-panel-2',
                )}
              >
                <span className="flex min-w-0 items-center gap-2">
                  <Icon className="h-3.5 w-3.5 shrink-0 text-fg-muted" aria-hidden="true" />
                  <span className="truncate">{name}</span>
                </span>
                <span className="truncate text-fg-muted">{kindLabel(entry.kind)}</span>
                <span className="truncate text-right tabular-nums text-fg-muted">
                  {formatBytes(entry.size)}
                </span>
                <span className="truncate tabular-nums text-fg-muted">
                  {formatDate(entry.addedAt)}
                </span>
                <span className="truncate text-fg-muted">{originLabel(entry.origin)}</span>
              </button>
            </li>
          );
        })}
      </ul>
    </section>
  );
}
