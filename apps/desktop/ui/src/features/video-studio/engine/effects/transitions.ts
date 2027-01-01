import type { Transition, VideoSpec } from '@archa/bindings';
import { EPS } from '../clips/constants';
import type { FoundClip } from '../clips/query';
import { ease } from '../easing';
import { IDENTITY_STYLE, type LayerStyle } from './style';

export interface TransitionWindow {
  readonly transition: Transition;
  readonly from: FoundClip;
  readonly to: FoundClip;
  readonly cut: number;
  readonly start: number;
  readonly end: number;
}

export interface ActiveTransition extends TransitionWindow {
  readonly progress: number;
}

export function indexClipsById(spec: VideoSpec): Map<string, FoundClip> {
  const map = new Map<string, FoundClip>();
  for (let trackIndex = 0; trackIndex < spec.tracks.length; trackIndex += 1) {
    const track = spec.tracks[trackIndex];
    if (!track) continue;
    for (let clipIndex = 0; clipIndex < track.clips.length; clipIndex += 1) {
      const clip = track.clips[clipIndex];
      if (!clip) continue;
      map.set(clip.id, { track, trackIndex, clip, clipIndex });
    }
  }
  return map;
}

function clamp01(value: number): number {
  if (!Number.isFinite(value)) return 0;
  return Math.max(0, Math.min(1, value));
}

/**
 * Returns the centred transition window `[cut - d/2, cut + d/2]` when valid:
 * both clips exist on the same non-hidden track and duration is positive.
 */
export function transitionWindow(
  spec: VideoSpec,
  transition: Transition,
  clipsById?: ReadonlyMap<string, FoundClip>,
): TransitionWindow | null {
  if (!Number.isFinite(transition.duration) || transition.duration <= 0) return null;
  const index = clipsById ?? indexClipsById(spec);
  const from = index.get(transition.from);
  const to = index.get(transition.to);
  if (!from || !to) return null;
  if (from.trackIndex !== to.trackIndex) return null;
  if (from.track.hidden) return null;

  const cut = to.clip.start;
  const half = transition.duration / 2;
  return {
    transition,
    from,
    to,
    cut,
    start: cut - half,
    end: cut + half,
  };
}

/**
 * Lists all valid transitions active at timeline time `t` with eased progress in `[0, 1]`.
 */
export function transitionsAt(spec: VideoSpec, t: number): ActiveTransition[] {
  const transitions = spec.transitions;
  if (!transitions || transitions.length === 0) return [];
  const clipsById = indexClipsById(spec);
  const active: ActiveTransition[] = [];

  for (const transition of transitions) {
    const win = transitionWindow(spec, transition, clipsById);
    if (!win) continue;
    if (t < win.start - EPS || t > win.end + EPS) continue;
    const raw = (t - win.start) / transition.duration;
    const progress = ease(transition.easing || 'easeInOut', clamp01(raw));
    active.push({ ...win, progress });
  }

  return active;
}

export function transitionStyle(active: ActiveTransition, role: 'from' | 'to'): LayerStyle {
  const p = active.progress;
  switch (active.transition.kind) {
    case 'crossfade':
      return role === 'to' ? { ...IDENTITY_STYLE, opacity: p } : IDENTITY_STYLE;
    case 'slideLeft':
      return role === 'from'
        ? { ...IDENTITY_STYLE, offsetX: -p }
        : { ...IDENTITY_STYLE, offsetX: 1 - p };
    case 'slideRight':
      return role === 'from'
        ? { ...IDENTITY_STYLE, offsetX: p }
        : { ...IDENTITY_STYLE, offsetX: -(1 - p) };
    case 'wipeLeft':
      return role === 'to' ? { ...IDENTITY_STYLE, reveal: { x0: 1 - p, x1: 1 } } : IDENTITY_STYLE;
    case 'wipeRight':
      return role === 'to' ? { ...IDENTITY_STYLE, reveal: { x0: 0, x1: p } } : IDENTITY_STYLE;
  }
}
