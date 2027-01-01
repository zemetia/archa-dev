import type { Transition, TransitionKind, VideoSpec } from '@archa/bindings';
import { TRANSITION_DURATION } from '../effects/catalog';
import { ADJACENT_EPS, findClipLocation, isValidEasingOrEmpty, TIME_EPS } from './validate';

function uniqueTransitionId(existing: readonly Transition[]): string {
  const used = new Set(existing.map((t) => t.id));
  for (let n = 1; n <= 1_000_000; n += 1) {
    const id = `tr-${n}`;
    if (!used.has(id)) return id;
  }
  return 'tr-1';
}

function withTransitions(spec: VideoSpec, transitions: Transition[]): VideoSpec {
  if (transitions.length === 0) {
    const { transitions: _removed, ...rest } = spec;
    return rest;
  }
  return { ...spec, transitions };
}

/**
 * Adds or replaces the transition between adjacent clips `fromClip` and `toClip`.
 * Returns `{ spec, transitionId: '' }` unchanged if clips are missing, not adjacent,
 * duration is out of bounds, easing is unknown, or another transition already uses an edge.
 */
export function setTransition(
  spec: VideoSpec,
  fromClip: string,
  toClip: string,
  kind: TransitionKind,
  duration: number,
  easing: string,
): { spec: VideoSpec; transitionId: string } {
  if (!isValidEasingOrEmpty(easing)) return { spec, transitionId: '' };

  const fromLoc = findClipLocation(spec, fromClip);
  const toLoc = findClipLocation(spec, toClip);
  if (!fromLoc || !toLoc) return { spec, transitionId: '' };
  if (fromLoc.trackIndex !== toLoc.trackIndex) return { spec, transitionId: '' };

  const fromEnd = fromLoc.clip.start + fromLoc.clip.duration;
  if (Math.abs(fromEnd - toLoc.clip.start) > ADJACENT_EPS) {
    return { spec, transitionId: '' };
  }

  const limit = Math.min(fromLoc.clip.duration, toLoc.clip.duration);
  if (
    !Number.isFinite(duration) ||
    duration < TRANSITION_DURATION.min - TIME_EPS ||
    duration > TRANSITION_DURATION.max + TIME_EPS ||
    duration > limit + TIME_EPS
  ) {
    return { spec, transitionId: '' };
  }

  const existing = spec.transitions ?? [];
  const sameIdx = existing.findIndex((t) => t.from === fromClip && t.to === toClip);
  if (sameIdx !== -1) {
    const current = existing[sameIdx];
    if (!current) return { spec, transitionId: '' };
    const next = existing.map((t, i) => (i === sameIdx ? { ...t, kind, duration, easing } : t));
    return { spec: { ...spec, transitions: next }, transitionId: current.id };
  }

  if (existing.some((t) => t.from === fromClip || t.to === toClip)) {
    return { spec, transitionId: '' };
  }

  const transitionId = uniqueTransitionId(existing);
  const transition: Transition = {
    id: transitionId,
    from: fromClip,
    to: toClip,
    kind,
    duration,
    easing,
  };
  return { spec: { ...spec, transitions: [...existing, transition] }, transitionId };
}

/**
 * Removes the transition with the given `id`.
 * Returns `spec` unchanged if no transition has that id.
 */
export function removeTransition(spec: VideoSpec, id: string): VideoSpec {
  const existing = spec.transitions;
  if (!existing?.some((t) => t.id === id)) return spec;
  const next = existing.filter((t) => t.id !== id);
  return withTransitions(spec, next);
}
