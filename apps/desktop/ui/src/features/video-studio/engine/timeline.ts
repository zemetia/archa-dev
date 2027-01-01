import type { Shot, ShotSlot, TimeLocation, VideoSpec } from './types';

export function buildSlots(shots: ReadonlyArray<Shot>): ShotSlot[] {
  const slots: ShotSlot[] = [];
  let start = 0;
  for (let index = 0; index < shots.length; index++) {
    const shot = shots[index];
    if (!shot) continue;
    slots.push({ index, shot, start });
    start += shot.duration;
  }
  return slots;
}

export function totalDuration(shots: ReadonlyArray<Shot>): number {
  let total = 0;
  for (const shot of shots) {
    total += shot.duration;
  }
  return total;
}

/**
 * Maps a global time `t` to the shot index and local time within that shot.
 * Clamps `t` to `[0, totalDuration]`; exact boundaries resolve to the later shot at `localT = 0`,
 * and `t` at or past the end resolves to the last shot at `localT = shot.duration`.
 */
export function locate(shots: ReadonlyArray<Shot>, t: number): TimeLocation {
  const lastIndex = shots.length - 1;
  const lastShot = shots[lastIndex];
  if (!lastShot) return { index: 0, localT: 0 };
  const total = totalDuration(shots);
  const clamped = Math.min(total, Math.max(0, t));
  if (clamped >= total) {
    return { index: lastIndex, localT: lastShot.duration };
  }
  let start = 0;
  for (let index = 0; index < shots.length; index++) {
    const shot = shots[index];
    if (!shot) continue;
    if (clamped < start + shot.duration) {
      return { index, localT: clamped - start };
    }
    start += shot.duration;
  }
  return { index: lastIndex, localT: lastShot.duration };
}

export function frameCount(spec: VideoSpec): number {
  return Math.max(1, Math.round(totalDuration(spec.shots) * spec.fps));
}

export function frameTime(n: number, fps: number): number {
  return n / fps;
}
