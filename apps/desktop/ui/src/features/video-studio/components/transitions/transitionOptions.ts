import type { Clip, Track, Transition, VideoSpec } from '@archa/bindings';
import { ADJACENT_EPS, clipEnd, findClip, TRANSITION_DURATION } from '../engineBridge';

export interface AdjacentPair {
  readonly from: Clip;
  readonly to: Clip;
}

export interface TrackTransitionMarker {
  readonly transition: Transition;
  readonly from: Clip;
  readonly to: Clip;
  readonly cut: number;
}

/** Returns the adjacent next clip on the same track (`|end - next.start| <= 0.02s`), if any. */
export function findAdjacentNextClip(spec: VideoSpec, clipId: string): AdjacentPair | null {
  const found = findClip(spec, clipId);
  if (!found) return null;
  const end = clipEnd(found.clip);
  for (const other of found.track.clips) {
    if (other.id === clipId) continue;
    if (Math.abs(end - other.start) <= ADJACENT_EPS) {
      return { from: found.clip, to: other };
    }
  }
  return null;
}

export function findTransitionForEdge(
  spec: VideoSpec,
  fromId: string,
  toId: string,
): Transition | null {
  return spec.transitions?.find((t) => t.from === fromId && t.to === toId) ?? null;
}

export function maxTransitionDuration(from: Clip, to: Clip): number {
  return Math.max(
    TRANSITION_DURATION.min,
    Math.min(TRANSITION_DURATION.max, from.duration, to.duration),
  );
}

export function listTrackTransitions(spec: VideoSpec, track: Track): TrackTransitionMarker[] {
  const transitions = spec.transitions;
  if (!transitions || transitions.length === 0) return [];
  const byId = new Map(track.clips.map((c) => [c.id, c]));
  const markers: TrackTransitionMarker[] = [];
  for (const transition of transitions) {
    const from = byId.get(transition.from);
    const to = byId.get(transition.to);
    if (!from || !to) continue;
    markers.push({ transition, from, to, cut: to.start });
  }
  return markers;
}
