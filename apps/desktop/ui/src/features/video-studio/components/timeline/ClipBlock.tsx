import type { Clip, ClipKind } from '@archa/bindings';
import { Box, Film, Image, type LucideIcon, Music, Type } from 'lucide-react';
import { memo, type PointerEvent, useMemo } from 'react';
import { cn } from '../cn';
import { HANDLE_WIDTH } from './constants';
import type { DragMode } from './dragMath';
import { timeToPx } from './geometry';
import { allClipKeyframeTimes } from './keyframeLaneMath';

const KIND_ICONS: Record<ClipKind, LucideIcon> = {
  scene: Box,
  video: Film,
  image: Image,
  text: Type,
  audio: Music,
};

const KIND_CLASSES: Record<ClipKind, string> = {
  scene: 'bg-accent/25 border-accent/50 text-fg',
  video: 'bg-ok/20 border-ok/45 text-fg',
  image: 'bg-agent/20 border-agent/45 text-fg',
  text: 'bg-warn/20 border-warn/45 text-fg',
  audio: 'bg-accent-soft border-line text-fg',
};

export interface ClipBlockProps {
  clip: Clip;
  trackId: string;
  pxPerSecond: number;
  selected: boolean;
  fps: number;
  draftStart?: number;
  draftDuration?: number;
  onSelect: (clipId: string) => void;
  onStartDrag: (e: PointerEvent<HTMLElement>, clip: Clip, trackId: string, mode: DragMode) => void;
  onNudge: (clipId: string, deltaSeconds: number) => void;
}

export const ClipBlock = memo(function ClipBlock({
  clip,
  trackId,
  pxPerSecond,
  selected,
  fps,
  draftStart,
  draftDuration,
  onSelect,
  onStartDrag,
  onNudge,
}: ClipBlockProps) {
  const start = draftStart ?? clip.start;
  const duration = draftDuration ?? clip.duration;
  const left = timeToPx(start, pxPerSecond);
  const width = Math.max(12, timeToPx(duration, pxPerSecond));
  const Icon = KIND_ICONS[clip.kind];
  const isDragging = draftStart !== undefined || draftDuration !== undefined;
  const showTrimHint = (clip.kind === 'video' || clip.kind === 'scene') && width >= 64;
  const trimLabel = clip.trimIn > 0.01 ? `+${clip.trimIn.toFixed(1)}s` : '';
  const hasEffects = Boolean(clip.effects && clip.effects.length > 0);
  const kfTimes = useMemo(() => allClipKeyframeTimes(clip), [clip]);

  return (
    <button
      type="button"
      data-clip-id={clip.id}
      aria-pressed={selected}
      aria-label={`${clip.kind} clip ${clip.name}, ${duration.toFixed(1)} seconds`}
      title={`${clip.name} (${start.toFixed(2)}s - ${(start + duration).toFixed(2)}s)`}
      style={{ left, width }}
      onClick={(e) => {
        e.stopPropagation();
        onSelect(clip.id);
      }}
      onPointerDown={(e) => {
        if (e.button !== 0) return;
        e.stopPropagation();
        onSelect(clip.id);
        onStartDrag(e, clip, trackId, 'move');
      }}
      onKeyDown={(e) => {
        if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') {
          e.preventDefault();
          e.stopPropagation();
          const step = e.shiftKey ? 1 : 1 / Math.max(1, fps);
          onNudge(clip.id, e.key === 'ArrowRight' ? step : -step);
        }
      }}
      className={cn(
        'group absolute top-1 bottom-1 flex cursor-grab select-none items-center gap-1 overflow-hidden rounded-md border px-1.5 text-[11px] outline-none transition-shadow active:cursor-grabbing',
        KIND_CLASSES[clip.kind],
        selected ? 'z-10 ring-2 ring-accent' : 'hover:border-fg-subtle',
        isDragging && 'z-20 opacity-85 shadow-lg',
      )}
    >
      <span
        role="presentation"
        style={{ width: HANDLE_WIDTH }}
        onPointerDown={(e) => {
          if (e.button !== 0) return;
          e.stopPropagation();
          onSelect(clip.id);
          onStartDrag(e, clip, trackId, 'trim-start');
        }}
        className="absolute inset-y-0 left-0 cursor-ew-resize rounded-l-md bg-fg/0 transition-colors group-hover:bg-fg/25 hover:!bg-accent"
      />

      <Icon className="h-3 w-3 shrink-0 opacity-80" />
      <span className="truncate font-medium">{clip.name}</span>
      {hasEffects && (
        <span
          aria-hidden="true"
          className="ml-auto shrink-0 rounded bg-accent/25 px-1 text-[9px] font-semibold uppercase leading-tight text-accent"
        >
          fx
        </span>
      )}
      {showTrimHint && trimLabel && (
        <span
          className={cn('shrink-0 text-[10px] tabular-nums opacity-65', !hasEffects && 'ml-auto')}
        >
          {trimLabel}
        </span>
      )}

      {kfTimes.length > 0 && (
        <span aria-hidden="true" className="pointer-events-none absolute inset-x-0 bottom-0 h-1.5">
          {kfTimes.map((t) => (
            <span
              key={t}
              style={{ left: timeToPx(t, pxPerSecond) }}
              className="absolute bottom-0.5 h-1.5 w-1.5 -translate-x-1/2 rotate-45 bg-accent/85"
            />
          ))}
        </span>
      )}

      <span
        role="presentation"
        style={{ width: HANDLE_WIDTH }}
        onPointerDown={(e) => {
          if (e.button !== 0) return;
          e.stopPropagation();
          onSelect(clip.id);
          onStartDrag(e, clip, trackId, 'trim-end');
        }}
        className="absolute inset-y-0 right-0 cursor-ew-resize rounded-r-md bg-fg/0 transition-colors group-hover:bg-fg/25 hover:!bg-accent"
      />
    </button>
  );
});
