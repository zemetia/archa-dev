import type { VideoSpec } from '@archa/bindings';
import { EPS } from './constants';
import { clipEnd } from './query';

export function snapPoints(
  spec: VideoSpec,
  exceptClipId: string | null,
  playhead: number,
): number[] {
  const raw: number[] = [0];
  if (Number.isFinite(playhead)) {
    raw.push(playhead);
  }
  for (const track of spec.tracks) {
    if (track.hidden) continue;
    for (const clip of track.clips) {
      if (clip.id === exceptClipId) continue;
      raw.push(clip.start);
      raw.push(clipEnd(clip));
    }
  }
  raw.sort((a, b) => a - b);
  const deduped: number[] = [];
  for (const point of raw) {
    if (!Number.isFinite(point)) continue;
    const prev = deduped[deduped.length - 1];
    if (prev === undefined || point - prev > EPS) {
      deduped.push(point);
    }
  }
  return deduped;
}

export function snapTime(
  t: number,
  points: readonly number[],
  threshold: number,
): { time: number; target: number | null } {
  let best: number | null = null;
  let bestDist = Number.POSITIVE_INFINITY;
  for (const point of points) {
    const dist = Math.abs(point - t);
    if (dist <= threshold && dist < bestDist) {
      best = point;
      bestDist = dist;
    }
  }
  return best === null ? { time: t, target: null } : { time: best, target: best };
}

export function snapClipStart(
  start: number,
  duration: number,
  points: readonly number[],
  threshold: number,
): { start: number; target: number | null } {
  const startSnap = snapTime(start, points, threshold);
  const endSnap = snapTime(start + duration, points, threshold);

  const startDist =
    startSnap.target === null ? Number.POSITIVE_INFINITY : Math.abs(startSnap.target - start);
  const endDist =
    endSnap.target === null
      ? Number.POSITIVE_INFINITY
      : Math.abs(endSnap.target - (start + duration));

  if (startSnap.target === null && endSnap.target === null) {
    return { start, target: null };
  }
  if (startDist <= endDist) {
    return { start: startSnap.time, target: startSnap.target };
  }
  return { start: endSnap.time - duration, target: endSnap.target };
}

export function thresholdSeconds(pxPerSecond: number, px = 8): number {
  if (!Number.isFinite(pxPerSecond) || pxPerSecond <= 0) {
    return 0;
  }
  return px / pxPerSecond;
}
