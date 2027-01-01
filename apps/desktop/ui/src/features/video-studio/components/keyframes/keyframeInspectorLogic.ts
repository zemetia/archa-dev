import type { VideoSpec } from '@archa/bindings';
import { moveKeyframe } from '../engineBridge';

/** A typed number, or null while the field is empty or holds no number yet (nothing to apply). */
export function parseField(raw: string): number | null {
  if (raw.trim() === '') return null;
  const n = Number(raw);
  return Number.isFinite(n) ? n : null;
}

/**
 * Moves the selected keyframe to the typed time (clamped to the clip). Returns the new spec and the time to
 * select, or null when the move is refused (another keyframe is already there, or the field is empty): the
 * selection must then stay on the keyframe that did not move.
 */
export function moveSelectedKeyframe(
  spec: VideoSpec,
  clip: { id: string; duration: number },
  property: string,
  fromT: number,
  raw: string,
): { spec: VideoSpec; t: number } | null {
  const typed = parseField(raw);
  if (typed === null) return null;
  const t = Math.max(0, Math.min(clip.duration, typed));
  const next = moveKeyframe(spec, clip.id, property, fromT, t);
  return next === spec ? null : { spec: next, t };
}
