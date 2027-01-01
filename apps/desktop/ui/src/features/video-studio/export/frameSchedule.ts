import type { VideoSpec } from '@archa/bindings';
import { locate } from '../engine/timeline';

export interface ScheduledFrame {
  /** Index of the shot in `spec.shots`. */
  shotIndex: number;
  /** Seconds inside that shot. */
  localT: number;
}

/**
 * The shot and shot-local time of frame `n`. Frame `n` shows time `n / fps`, the same clock the preview uses, so the
 * export is the preview frame for frame. The last frame stays inside the last shot.
 */
export function scheduleFrame(spec: VideoSpec, n: number): ScheduledFrame {
  const { index, localT } = locate(spec.shots, n / spec.fps);
  return { shotIndex: index, localT };
}
