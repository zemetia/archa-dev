import {
  type DragEvent,
  type KeyboardEvent,
  type MouseEvent,
  useEffect,
  useMemo,
  useRef,
  useState,
} from 'react';
import { formatBytes } from '../logic/format';
import { gridColumns, visibleRange } from '../logic/virtual';
import { useAssetsStore } from '../state/assetsStore';
import type { AssetEntry, SelectMode } from '../types';
import { AssetThumb } from './AssetThumb';
import { ASSET_DRAG_TYPE, fileName } from './assetIcons';
import { cn } from './cn';

const CELL_WIDTH = 112;
const CELL_HEIGHT = 132;
const GAP = 8;

export interface AssetGridProps {
  onDeleteRequest: (paths: string[]) => void;
  onContextMenuRequest: (entry: AssetEntry, x: number, y: number) => void;
}

function selectModeFromEvent(event: MouseEvent): SelectMode {
  if (event.shiftKey) return 'range';
  if (event.ctrlKey || event.metaKey) return 'toggle';
  return 'single';
}

export function AssetGrid({ onDeleteRequest, onContextMenuRequest }: AssetGridProps) {
  const entries = useAssetsStore((s) => s.entries);
  const selected = useAssetsStore((s) => s.selected);
  const select = useAssetsStore((s) => s.select);
  const selectAll = useAssetsStore((s) => s.selectAll);

  const containerRef = useRef<HTMLElement | null>(null);
  const [scrollTop, setScrollTop] = useState(0);
  const [viewport, setViewport] = useState({ width: 480, height: 320 });

  useEffect(() => {
    const el = containerRef.current;
    if (!el || typeof ResizeObserver === 'undefined') return;
    const observer = new ResizeObserver((items) => {
      const rect = items[0]?.contentRect;
      if (!rect) return;
      setViewport({ width: rect.width, height: rect.height });
    });
    observer.observe(el);
    return () => observer.disconnect();
  }, []);

  const selectedSet = useMemo(() => new Set(selected), [selected]);
  const cols = gridColumns(Math.max(0, viewport.width - 16), CELL_WIDTH, GAP);
  const rowCount = Math.ceil(entries.length / cols);
  const rowHeight = CELL_HEIGHT + GAP;
  const range = visibleRange(scrollTop, viewport.height, rowHeight, rowCount);

  const visibleRows = useMemo(() => {
    const rows: Array<{ rowIndex: number; items: AssetEntry[] }> = [];
    for (let r = range.start; r < range.end; r += 1) {
      const start = r * cols;
      rows.push({ rowIndex: r, items: entries.slice(start, start + cols) });
    }
    return rows;
  }, [cols, entries, range.end, range.start]);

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
      aria-label="Asset grid"
      onScroll={(e) => setScrollTop(e.currentTarget.scrollTop)}
      onKeyDown={handleKeyDown}
      className="flex-1 overflow-y-auto p-2"
    >
      <div style={{ paddingTop: range.padTop, paddingBottom: range.padBottom }}>
        <ul className="flex flex-col" style={{ gap: GAP }}>
          {visibleRows.map(({ rowIndex, items }) => (
            <li
              key={`row-${rowIndex * cols}`}
              className="grid"
              style={{
                gridTemplateColumns: `repeat(${cols}, minmax(0, ${CELL_WIDTH}px))`,
                gap: GAP,
              }}
            >
              {items.map((entry) => {
                const isSelected = selectedSet.has(entry.path);
                const name = fileName(entry.path);
                return (
                  <button
                    key={entry.path}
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
                    style={{ height: CELL_HEIGHT }}
                    className={cn(
                      'flex w-full flex-col items-center gap-1 rounded-lg border bg-panel p-1.5 text-left transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent',
                      isSelected
                        ? 'border-accent ring-2 ring-accent'
                        : 'border-line hover:bg-panel-2',
                    )}
                  >
                    <AssetThumb entry={entry} size={84} />
                    <span className="w-full truncate text-center text-[11px] text-fg">{name}</span>
                    <span className="w-full truncate text-center text-[9px] tabular-nums text-fg-muted">
                      {formatBytes(entry.size)}
                    </span>
                  </button>
                );
              })}
            </li>
          ))}
        </ul>
      </div>
    </section>
  );
}
