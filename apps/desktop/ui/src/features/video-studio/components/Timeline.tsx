import type { VideoSpec } from '@archa/bindings';
import { Pause, Play } from 'lucide-react';
import { useMemo, useRef } from 'react';
import { buildSlots, frameCount, totalDuration } from '../engine/timeline';
import { clampPlayhead, formatTime } from '../state/playhead';
import { cn } from './cn';

export interface TimelineProps {
  spec: VideoSpec;
  playhead: number;
  playing: boolean;
  selectedShotId: string | null;
  onTogglePlay: () => void;
  onSeek: (t: number) => void;
  onSelectShot: (id: string) => void;
}

export function Timeline({
  spec,
  playhead,
  playing,
  selectedShotId,
  onTogglePlay,
  onSeek,
  onSelectShot,
}: TimelineProps) {
  const trackRef = useRef<HTMLDivElement | null>(null);
  const slots = useMemo(() => buildSlots(spec.shots), [spec.shots]);
  const total = useMemo(() => totalDuration(spec.shots), [spec.shots]);
  const totalFrames = useMemo(() => frameCount(spec), [spec]);
  const currentFrame = Math.min(totalFrames, Math.max(0, Math.round(playhead * spec.fps)));
  const progressPct = total > 0 ? clampPlayhead(playhead / total, 1) * 100 : 0;

  const seekFromClientX = (clientX: number) => {
    const el = trackRef.current;
    if (!el || total <= 0) return;
    const rect = el.getBoundingClientRect();
    if (rect.width <= 0) return;
    const ratio = (clientX - rect.left) / rect.width;
    onSeek(clampPlayhead(ratio * total, total));
  };

  return (
    <div className="flex flex-col gap-2 rounded-xl border border-line bg-panel px-3 py-2.5">
      <div className="flex items-center gap-3">
        <button
          type="button"
          onClick={onTogglePlay}
          disabled={total <= 0}
          aria-label={playing ? 'Pause' : 'Play'}
          title={playing ? 'Pause (Space)' : 'Play (Space)'}
          className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-accent text-white transition-opacity hover:opacity-90 disabled:pointer-events-none disabled:opacity-40"
        >
          {playing ? <Pause className="h-3.5 w-3.5" /> : <Play className="h-3.5 w-3.5" />}
        </button>

        <div className="flex items-center gap-1.5 text-[12px] tabular-nums text-fg">
          <span>{formatTime(playhead)}</span>
          <span className="text-fg-muted">/</span>
          <span className="text-fg-muted">{formatTime(total)}</span>
        </div>

        <div className="ml-auto text-[11px] tabular-nums text-fg-muted">
          Frame {currentFrame} / {totalFrames}
        </div>
      </div>

      <div
        ref={trackRef}
        role="slider"
        tabIndex={0}
        aria-label="Timeline scrubber"
        aria-valuemin={0}
        aria-valuemax={Number(total.toFixed(2))}
        aria-valuenow={Number(playhead.toFixed(2))}
        onPointerDown={(event) => {
          event.currentTarget.setPointerCapture(event.pointerId);
          seekFromClientX(event.clientX);
        }}
        onPointerMove={(event) => {
          if (event.buttons !== 1) return;
          seekFromClientX(event.clientX);
        }}
        onKeyDown={(event) => {
          if (total <= 0) return;
          const step = event.shiftKey ? 1 : 1 / Math.max(1, spec.fps);
          if (event.key === 'ArrowRight') {
            event.preventDefault();
            onSeek(clampPlayhead(playhead + step, total));
          } else if (event.key === 'ArrowLeft') {
            event.preventDefault();
            onSeek(clampPlayhead(playhead - step, total));
          }
        }}
        className="relative flex h-9 cursor-pointer select-none items-stretch gap-0.5 overflow-hidden rounded-lg border border-line bg-panel-2 p-0.5 outline-none focus-visible:ring-1 focus-visible:ring-accent"
      >
        {slots.map(({ shot, start }) => {
          const widthPct = total > 0 ? (shot.duration / total) * 100 : 0;
          const selected = shot.id === selectedShotId;
          return (
            <button
              key={shot.id}
              type="button"
              style={{ width: `${widthPct}%` }}
              onClick={(event) => {
                event.stopPropagation();
                onSelectShot(shot.id);
                onSeek(start);
              }}
              title={`${shot.title} (${shot.duration.toFixed(1)}s)`}
              className={cn(
                'flex min-w-0 items-center overflow-hidden rounded-md px-2 text-left text-[11px] transition-colors',
                selected
                  ? 'bg-panel-3 text-fg ring-1 ring-accent'
                  : 'bg-panel text-fg-muted hover:bg-panel-3 hover:text-fg',
              )}
            >
              <span className="truncate">{shot.title}</span>
            </button>
          );
        })}

        <div
          aria-hidden="true"
          style={{ left: `${progressPct}%` }}
          className="pointer-events-none absolute inset-y-0 w-0.5 -translate-x-1/2 bg-accent"
        />
      </div>
    </div>
  );
}
