import type { Clip, Keyframe, Shot } from '@archa/bindings';
import { MATCH_EPS, parsePropertyKey } from '../engineBridge';
import { clamp, snapToFrame, timeToPx } from './geometry';

export function clipTimeFromPlayhead(playhead: number, clip: Clip): number {
  const duration = Number.isFinite(clip.duration) && clip.duration > 0 ? clip.duration : 0;
  return clamp(playhead - clip.start, 0, duration);
}

export function keyframeTimelineX(clipStart: number, t: number, pxPerSecond: number): number {
  return timeToPx(clipStart + t, pxPerSecond);
}

export function neighborBounds(
  list: readonly Keyframe[],
  index: number,
): { prevT: number | null; nextT: number | null } {
  const prev = index > 0 ? list[index - 1] : undefined;
  const next = index < list.length - 1 ? list[index + 1] : undefined;
  return {
    prevT: prev ? prev.t : null,
    nextT: next ? next.t : null,
  };
}

/**
 * Computes the clamped, frame-snapped keyframe time during horizontal drag,
 * staying within `[0, duration]` and never crossing neighboring keyframes.
 */
export function keyframeTimeFromDrag(
  originClientX: number,
  clientX: number,
  originT: number,
  pxPerSecond: number,
  fps: number,
  duration: number,
  prevT: number | null,
  nextT: number | null,
): number {
  const safePx = Math.max(1, pxPerSecond);
  const deltaSec = (clientX - originClientX) / safePx;
  const raw = snapToFrame(originT + deltaSec, fps);
  const margin = MATCH_EPS * 2;
  const minT = prevT === null ? 0 : prevT + margin;
  const maxT = nextT === null ? Math.max(0, duration) : nextT - margin;
  if (minT >= maxT) return originT;
  return clamp(raw, minT, maxT);
}

/** Returns sorted unique keyframe times across all animated properties of `clip`. */
export function allClipKeyframeTimes(clip: Clip): number[] {
  const map = clip.keyframes;
  if (!map) return [];
  const raw: number[] = [];
  for (const list of Object.values(map)) {
    for (const kf of list) {
      if (Number.isFinite(kf.t)) raw.push(kf.t);
    }
  }
  if (raw.length === 0) return [];
  raw.sort((a, b) => a - b);
  const unique: number[] = [];
  for (const t of raw) {
    const last = unique[unique.length - 1];
    if (last === undefined || Math.abs(t - last) > MATCH_EPS) {
      unique.push(t);
    }
  }
  return unique;
}

const LAYOUT_LABELS: Record<string, string> = {
  x: 'Position X',
  y: 'Position Y',
  scale: 'Scale',
  rotation: 'Rotation',
  opacity: 'Opacity',
};

export function propertyLabel(property: string, clip?: Clip | null, shot?: Shot | null): string {
  const parsed = parsePropertyKey(property);
  if (!parsed) return property;
  if (parsed.kind === 'layout') return LAYOUT_LABELS[parsed.key] ?? parsed.key;
  if (parsed.kind === 'color') return 'Text color';
  if (parsed.kind === 'volume') return 'Volume';
  if (parsed.kind === 'param') {
    const found = shot?.params.find((p) => p.key === parsed.key);
    return found?.label ?? parsed.key;
  }
  const fx = clip?.effects?.find((e) => e.id === parsed.effectId);
  return fx ? `${fx.kind}.${parsed.param}` : `${parsed.effectId}.${parsed.param}`;
}

/** Finds the outgoing keyframe whose segment `(kf.t, next.t)` contains `t`. */
export function segmentKeyframeAt(list: readonly Keyframe[], t: number): Keyframe | null {
  for (let i = 0; i < list.length - 1; i += 1) {
    const curr = list[i];
    const next = list[i + 1];
    if (curr && next && t >= curr.t && t <= next.t) {
      return curr;
    }
  }
  return null;
}
