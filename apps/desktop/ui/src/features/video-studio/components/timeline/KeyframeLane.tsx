import type { Clip, Keyframe, Shot, VideoSpec } from '@archa/bindings';
import { type PointerEvent, useRef } from 'react';
import { MATCH_EPS, moveKeyframe, useKeyframeSelectionStore } from '../engineBridge';
import { cn } from '../cn';
import {
  keyframeTimeFromDrag,
  keyframeTimelineX,
  neighborBounds,
  propertyLabel,
} from './keyframeLaneMath';

export interface KeyframeLaneProps {
  clip: Clip;
  shot: Shot | null;
  widthPx: number;
  pxPerSecond: number;
  fps: number;
  onSeek: (t: number) => void;
  onUpdateSpec: (fn: (spec: VideoSpec) => VideoSpec, opts?: { coalesceKey?: string }) => void;
}

export const KF_ROW_HEIGHT = 22;

export function KeyframeLaneHeader({ clip, shot }: { clip: Clip; shot: Shot | null }) {
  const entries = Object.entries(clip.keyframes ?? {}).filter(([, list]) => list.length > 0);
  if (entries.length === 0) return null;

  return (
    <div className="flex flex-col border-b border-r border-line bg-panel-2/70">
      {entries.map(([prop]) => (
        <div
          key={prop}
          style={{ height: KF_ROW_HEIGHT }}
          className="flex items-center truncate px-2 text-[10px] text-fg-muted"
          title={propertyLabel(prop, clip, shot)}
        >
          <span className="truncate">{propertyLabel(prop, clip, shot)}</span>
        </div>
      ))}
    </div>
  );
}

export function KeyframeLane({
  clip,
  shot,
  widthPx,
  pxPerSecond,
  fps,
  onSeek,
  onUpdateSpec,
}: KeyframeLaneProps) {
  const selected = useKeyframeSelectionStore((s) => s.selected);
  const select = useKeyframeSelectionStore((s) => s.select);
  const dragRef = useRef<{
    property: string;
    currentT: number;
    originClientX: number;
    originT: number;
    prevT: number | null;
    nextT: number | null;
  } | null>(null);

  const entries = Object.entries(clip.keyframes ?? {}).filter(([, list]) => list.length > 0);
  if (entries.length === 0) return null;

  const startDrag = (
    e: PointerEvent<HTMLButtonElement>,
    property: string,
    list: readonly Keyframe[],
    index: number,
  ) => {
    if (e.button !== 0) return;
    const kf = list[index];
    if (!kf) return;
    e.stopPropagation();
    const target = e.currentTarget;
    target.setPointerCapture(e.pointerId);
    const { prevT, nextT } = neighborBounds(list, index);
    select({ clipId: clip.id, property, t: kf.t });
    onSeek(clip.start + kf.t);

    dragRef.current = {
      property,
      currentT: kf.t,
      originClientX: e.clientX,
      originT: kf.t,
      prevT,
      nextT,
    };

    const onMove = (ev: globalThis.PointerEvent) => {
      const d = dragRef.current;
      if (!d) return;
      const next = keyframeTimeFromDrag(
        d.originClientX,
        ev.clientX,
        d.originT,
        pxPerSecond,
        fps,
        clip.duration,
        d.prevT,
        d.nextT,
      );
      if (Math.abs(next - d.currentT) <= MATCH_EPS * 0.5) return;
      const fromT = d.currentT;
      d.currentT = next;
      onUpdateSpec((spec) => moveKeyframe(spec, clip.id, d.property, fromT, next), {
        coalesceKey: `kf-drag:${clip.id}:${d.property}`,
      });
      select({ clipId: clip.id, property: d.property, t: next });
      onSeek(clip.start + next);
    };

    const cleanup = () => {
      dragRef.current = null;
      target.removeEventListener('pointermove', onMove);
      target.removeEventListener('pointerup', cleanup);
      target.removeEventListener('pointercancel', cleanup);
    };

    target.addEventListener('pointermove', onMove);
    target.addEventListener('pointerup', cleanup);
    target.addEventListener('pointercancel', cleanup);
  };

  return (
    <div style={{ width: widthPx }} className="flex flex-col border-b border-line bg-panel-2/30">
      {entries.map(([prop, list]) => {
        const label = propertyLabel(prop, clip, shot);
        return (
          <div key={prop} style={{ height: KF_ROW_HEIGHT }} className="relative">
            {list.slice(0, -1).map((kf, i) => {
              const next = list[i + 1];
              if (!next) return null;
              const x0 = keyframeTimelineX(clip.start, kf.t, pxPerSecond);
              const x1 = keyframeTimelineX(clip.start, next.t, pxPerSecond);
              return (
                <button
                  key={`seg-${i}`}
                  type="button"
                  aria-label={`Select segment easing for ${label} at ${kf.t.toFixed(2)}s`}
                  style={{ left: x0, width: Math.max(2, x1 - x0) }}
                  onClick={(e) => {
                    e.stopPropagation();
                    select({ clipId: clip.id, property: prop, t: kf.t });
                    onSeek(clip.start + kf.t);
                  }}
                  className="absolute top-1/2 h-1.5 -translate-y-1/2 cursor-pointer border-y border-transparent bg-accent/35 transition-colors hover:bg-accent/65"
                />
              );
            })}
            {list.map((kf, i) => {
              const x = keyframeTimelineX(clip.start, kf.t, pxPerSecond);
              const isSelected =
                selected?.clipId === clip.id &&
                selected.property === prop &&
                Math.abs(selected.t - kf.t) <= MATCH_EPS;
              return (
                <button
                  // Keyed by index, not time: a drag changes `t` and a remount would drop the pointer capture.
                  key={`kf-${i}`}
                  type="button"
                  aria-label={`Keyframe ${label} at ${kf.t.toFixed(2)}s`}
                  aria-pressed={isSelected}
                  style={{ left: x }}
                  onPointerDown={(e) => startDrag(e, prop, list, i)}
                  onClick={(e) => {
                    e.stopPropagation();
                    select({ clipId: clip.id, property: prop, t: kf.t });
                    onSeek(clip.start + kf.t);
                  }}
                  className={cn(
                    'absolute top-1/2 z-10 h-2.5 w-2.5 -translate-x-1/2 -translate-y-1/2 rotate-45 cursor-ew-resize border transition-transform hover:scale-125 focus:outline-none focus:ring-2 focus:ring-accent',
                    isSelected
                      ? 'border-fg bg-accent'
                      : 'border-accent bg-panel hover:bg-accent/50',
                  )}
                />
              );
            })}
          </div>
        );
      })}
    </div>
  );
}
