import type { Clip, VideoSpec } from '@archa/bindings';
import { sanitizeAnimation } from '../animation';
import { EPS, MIN_CLIP_SECONDS } from './constants';

/**
 * Mirrors Rust `upgrade::retime_shot`: scene clips that played the whole old source
 * follow the new length and ripple later clips on the same track; other clips of that
 * shot are clamped to the new source length (dropped if shorter than MIN_CLIP_SECONDS).
 */
export function retimeShot(spec: VideoSpec, shotId: string, newDuration: number): VideoSpec {
  const shotIndex = spec.shots.findIndex((s) => s.id === shotId);
  const shot = spec.shots[shotIndex];
  if (!shot || !Number.isFinite(newDuration)) return spec;

  const old = shot.duration;
  const next = Math.max(MIN_CLIP_SECONDS, newDuration);
  if (Math.abs(old - next) < EPS) return spec;

  const delta = next - old;
  const shots = spec.shots.map((s, i) => (i === shotIndex ? { ...s, duration: next } : s));

  const tracks = spec.tracks.map((track) => {
    const followed = track.clips
      .filter(
        (c) => c.shotId === shotId && Math.abs(c.trimIn) < EPS && Math.abs(c.duration - old) < EPS,
      )
      .map((c) => ({ start: c.start, id: c.id }))
      .sort((a, b) => b.start - a.start);

    let clips: Clip[] = track.clips.map((c) => ({ ...c }));
    for (const item of followed) {
      clips = clips.map((c) => {
        if (c.id === item.id) {
          return { ...c, duration: next };
        }
        if (c.start >= item.start + old - EPS) {
          return { ...c, start: Math.max(0, c.start + delta) };
        }
        return c;
      });
    }

    clips = clips
      .map((c) => {
        if (c.kind !== 'scene' || c.shotId !== shotId) return c;
        const trimIn = Math.min(Math.max(0, c.trimIn), Math.max(0, next - MIN_CLIP_SECONDS));
        const duration = Math.min(c.duration, next - trimIn);
        return { ...c, trimIn, duration };
      })
      .filter(
        (c) => c.kind !== 'scene' || c.shotId !== shotId || c.duration >= MIN_CLIP_SECONDS - EPS,
      );

    return { ...track, clips };
  });

  return sanitizeAnimation({ ...spec, shots, tracks });
}
