import {
  Copy,
  Magnet,
  Maximize2,
  Minus,
  Pause,
  Play,
  Plus,
  Redo2,
  Scissors,
  Trash2,
  Type,
  Undo2,
} from 'lucide-react';
import { cn } from '../cn';
import { MAX_ZOOM, MIN_ZOOM, ZOOM_STEP } from './constants';
import { formatTimecode } from './geometry';

export interface TimelineToolbarProps {
  playhead: number;
  total: number;
  fps: number;
  playing: boolean;
  hasSelection: boolean;
  canUndo: boolean;
  canRedo: boolean;
  snapEnabled: boolean;
  pxPerSecond: number;
  onTogglePlay: () => void;
  onSplit: () => void;
  onDelete: () => void;
  onDuplicate: () => void;
  onUndo: () => void;
  onRedo: () => void;
  onAddText: () => void;
  onAddTrack: () => void;
  onToggleSnap: () => void;
  onSetZoom: (pxPerSecond: number) => void;
  onZoomBy: (factor: number) => void;
  onFit: () => void;
}

const iconBtn =
  'flex h-7 w-7 shrink-0 items-center justify-center rounded-md text-fg-muted transition-colors hover:bg-panel-3 hover:text-fg disabled:pointer-events-none disabled:opacity-35';

export function TimelineToolbar({
  playhead,
  total,
  fps,
  playing,
  hasSelection,
  canUndo,
  canRedo,
  snapEnabled,
  pxPerSecond,
  onTogglePlay,
  onSplit,
  onDelete,
  onDuplicate,
  onUndo,
  onRedo,
  onAddText,
  onAddTrack,
  onToggleSnap,
  onSetZoom,
  onZoomBy,
  onFit,
}: TimelineToolbarProps) {
  const safeFps = Math.max(1, fps);
  const totalFrames = Math.max(0, Math.round(total * safeFps));
  const currentFrame = Math.min(totalFrames, Math.max(0, Math.round(playhead * safeFps)));

  return (
    <div className="flex flex-wrap items-center gap-1.5 border-b border-line px-2.5 py-1.5">
      <button
        type="button"
        onClick={onTogglePlay}
        disabled={total <= 0}
        aria-label={playing ? 'Pause' : 'Play'}
        title={playing ? 'Pause (Space)' : 'Play (Space)'}
        className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg bg-accent text-white transition-opacity hover:opacity-90 disabled:pointer-events-none disabled:opacity-40"
      >
        {playing ? <Pause className="h-3.5 w-3.5" /> : <Play className="h-3.5 w-3.5" />}
      </button>

      <div className="flex items-center gap-1 px-1 text-[11px] font-medium tabular-nums text-fg">
        <span>{formatTimecode(playhead, safeFps)}</span>
        <span className="text-fg-subtle">/</span>
        <span className="text-fg-muted">{formatTimecode(total, safeFps)}</span>
      </div>

      <span className="hidden text-[11px] tabular-nums text-fg-subtle sm:inline">
        F {currentFrame}/{totalFrames}
      </span>

      <div className="mx-1 h-4 w-px bg-line" />

      <button
        type="button"
        onClick={onSplit}
        disabled={total <= 0}
        aria-label="Split clip at playhead"
        title="Split at playhead (S)"
        className={iconBtn}
      >
        <Scissors className="h-3.5 w-3.5" />
      </button>
      <button
        type="button"
        onClick={onDelete}
        disabled={!hasSelection}
        aria-label="Delete selected clip"
        title="Delete (Del, Shift+Del to ripple)"
        className={iconBtn}
      >
        <Trash2 className="h-3.5 w-3.5" />
      </button>
      <button
        type="button"
        onClick={onDuplicate}
        disabled={!hasSelection}
        aria-label="Duplicate selected clip"
        title="Duplicate (Ctrl+D)"
        className={iconBtn}
      >
        <Copy className="h-3.5 w-3.5" />
      </button>

      <div className="mx-1 h-4 w-px bg-line" />

      <button
        type="button"
        onClick={onUndo}
        disabled={!canUndo}
        aria-label="Undo"
        title="Undo (Ctrl+Z)"
        className={iconBtn}
      >
        <Undo2 className="h-3.5 w-3.5" />
      </button>
      <button
        type="button"
        onClick={onRedo}
        disabled={!canRedo}
        aria-label="Redo"
        title="Redo (Ctrl+Shift+Z)"
        className={iconBtn}
      >
        <Redo2 className="h-3.5 w-3.5" />
      </button>

      <div className="mx-1 h-4 w-px bg-line" />

      <button
        type="button"
        onClick={onAddText}
        aria-label="Add text clip"
        title="Add text clip at playhead"
        className="flex h-7 items-center gap-1 rounded-md border border-line bg-panel-2 px-2 text-[11px] text-fg transition-colors hover:bg-panel-3"
      >
        <Type className="h-3 w-3" />
        <span>Text</span>
      </button>
      <button
        type="button"
        onClick={onAddTrack}
        aria-label="Add track"
        title="Add track"
        className="flex h-7 items-center gap-1 rounded-md border border-line bg-panel-2 px-2 text-[11px] text-fg transition-colors hover:bg-panel-3"
      >
        <Plus className="h-3 w-3" />
        <span>Track</span>
      </button>

      <div className="ml-auto flex items-center gap-1">
        <button
          type="button"
          onClick={onToggleSnap}
          aria-label="Toggle snapping"
          aria-pressed={snapEnabled}
          title="Snap (M) — hold Alt while dragging to bypass"
          className={cn(
            iconBtn,
            snapEnabled && 'bg-accent-soft text-accent-fg hover:bg-accent-soft',
          )}
        >
          <Magnet className="h-3.5 w-3.5" />
        </button>

        <button
          type="button"
          onClick={() => onZoomBy(1 / ZOOM_STEP)}
          aria-label="Zoom out"
          title="Zoom out (-)"
          className={iconBtn}
        >
          <Minus className="h-3.5 w-3.5" />
        </button>
        <input
          type="range"
          min={MIN_ZOOM}
          max={MAX_ZOOM}
          step={1}
          value={Math.round(pxPerSecond)}
          aria-label="Timeline zoom"
          onChange={(e) => onSetZoom(Number(e.target.value))}
          className="h-1 w-20 cursor-pointer appearance-none rounded bg-panel-3 accent-accent"
        />
        <button
          type="button"
          onClick={() => onZoomBy(ZOOM_STEP)}
          aria-label="Zoom in"
          title="Zoom in (+)"
          className={iconBtn}
        >
          <Plus className="h-3.5 w-3.5" />
        </button>
        <button
          type="button"
          onClick={onFit}
          aria-label="Fit timeline to view"
          title="Fit timeline"
          className="flex h-7 items-center gap-1 rounded-md border border-line bg-panel-2 px-2 text-[11px] text-fg-muted transition-colors hover:bg-panel-3 hover:text-fg"
        >
          <Maximize2 className="h-3 w-3" />
          <span>Fit</span>
        </button>
      </div>
    </div>
  );
}
