import { useMemo } from 'react';
import { RULER_HEIGHT } from './constants';
import { pxToTime, rulerTicks, snapToFrame, timeToPx } from './geometry';

export interface TimelineRulerProps {
  widthPx: number;
  pxPerSecond: number;
  total: number;
  fps: number;
  playhead: number;
  onSeek: (t: number) => void;
}

export function TimelineRuler({
  widthPx,
  pxPerSecond,
  total,
  fps,
  playhead,
  onSeek,
}: TimelineRulerProps) {
  const maxTime = Math.max(total, pxToTime(widthPx, pxPerSecond));
  const ticks = useMemo(() => rulerTicks(pxPerSecond, 0, maxTime), [maxTime, pxPerSecond]);

  const seekAtClientX = (el: HTMLElement, clientX: number) => {
    const rect = el.getBoundingClientRect();
    const x = clientX - rect.left;
    const raw = pxToTime(x, pxPerSecond);
    const snapped = snapToFrame(raw, fps);
    onSeek(Math.min(Math.max(0, snapped), Math.max(0, total)));
  };

  return (
    <div
      role="slider"
      tabIndex={0}
      aria-label="Timeline ruler scrubber"
      aria-valuemin={0}
      aria-valuemax={Number(total.toFixed(2))}
      aria-valuenow={Number(playhead.toFixed(2))}
      style={{ width: widthPx, height: RULER_HEIGHT }}
      onPointerDown={(e) => {
        e.currentTarget.setPointerCapture(e.pointerId);
        seekAtClientX(e.currentTarget, e.clientX);
      }}
      onPointerMove={(e) => {
        if (e.buttons !== 1) return;
        seekAtClientX(e.currentTarget, e.clientX);
      }}
      onKeyDown={(e) => {
        const step = e.shiftKey ? 1 : 1 / Math.max(1, fps);
        if (e.key === 'ArrowRight') {
          e.preventDefault();
          onSeek(Math.min(total, playhead + step));
        } else if (e.key === 'ArrowLeft') {
          e.preventDefault();
          onSeek(Math.max(0, playhead - step));
        }
      }}
      className="relative shrink-0 cursor-ew-resize select-none border-b border-line bg-panel-2 outline-none focus-visible:ring-1 focus-visible:ring-inset focus-visible:ring-accent"
    >
      {ticks.map((tick) => {
        const left = timeToPx(tick.time, pxPerSecond);
        return (
          <div
            key={tick.time}
            style={{ left }}
            className="pointer-events-none absolute bottom-0 flex flex-col items-start"
          >
            {tick.major && (
              <span className="mb-0.5 pl-1 text-[10px] leading-none tabular-nums text-fg-muted">
                {tick.label}
              </span>
            )}
            <div className={tick.major ? 'h-2.5 w-px bg-fg-subtle' : 'h-1.5 w-px bg-line'} />
          </div>
        );
      })}

      <div
        aria-hidden="true"
        style={{ left: timeToPx(playhead, pxPerSecond) }}
        className="pointer-events-none absolute bottom-0 h-2.5 w-2.5 -translate-x-1/2 rounded-b-sm rounded-t-full bg-accent"
      />
    </div>
  );
}
