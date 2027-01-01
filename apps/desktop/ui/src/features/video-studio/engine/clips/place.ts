import type { Track } from '@archa/bindings';
import { EPS } from './constants';
import { clipEnd } from './query';

export function resolveStart(
  track: Track,
  duration: number,
  desired: number,
  ignoreClipId?: string,
): number | null {
  if (!Number.isFinite(duration) || !Number.isFinite(desired) || duration <= 0) {
    return null;
  }
  const target = Math.max(0, desired);
  const others = track.clips.filter((c) => c.id !== ignoreClipId);
  const candidates: number[] = [target, 0];
  for (const other of others) {
    candidates.push(clipEnd(other));
    candidates.push(other.start - duration);
  }

  let best: number | null = null;
  let bestDist = Number.POSITIVE_INFINITY;
  for (const raw of candidates) {
    if (!Number.isFinite(raw) || raw < -EPS) continue;
    const candidate = Math.max(0, raw);
    const overlaps = others.some(
      (other) => candidate + duration > other.start + EPS && candidate < clipEnd(other) - EPS,
    );
    if (overlaps) continue;
    const dist = Math.abs(candidate - target);
    if (
      best === null ||
      dist < bestDist - EPS ||
      (Math.abs(dist - bestDist) <= EPS && candidate < best)
    ) {
      best = candidate;
      bestDist = dist;
    }
  }
  return best;
}
