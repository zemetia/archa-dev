import { toWorld } from '../lib/geometry';

type Cam = { x: number; y: number; zoom: number };

/** One wheel event reduced to what moves the camera (pointer position is canvas-relative). */
export type WheelStep = { zoom: boolean; dx: number; dy: number; deltaMode: number; sx: number; sy: number };

/** Camera after one wheel step: ctrl/meta zooms about the pointer, otherwise the wheel pans. */
export function applyWheelStep(cam: Cam, e: WheelStep): Cam {
  if (e.zoom) {
    const zoom = Math.min(64, Math.max(0.02, cam.zoom * Math.exp(-e.dy * 0.0025 * (e.deltaMode ? 30 : 1))));
    const w = toWorld(cam, e.sx, e.sy);
    return { zoom, x: e.sx - w.x * zoom, y: e.sy - w.y * zoom };
  }
  return { ...cam, x: cam.x - e.dx, y: cam.y - e.dy };
}

/**
 * Wheel events arrive faster than frames (high-rate mice and trackpads): they are queued and
 * applied together, in order, once per frame, so the result equals applying them one by one but
 * the store (and React) is touched once.
 */
export function foldWheelSteps(cam: Cam, steps: readonly WheelStep[]): Cam {
  let c = cam;
  for (const s of steps) c = applyWheelStep(c, s);
  return c;
}

/**
 * Camera after a two-finger pinch gesture: scales zoom by `nextDist / prevDist` while keeping
 * the world point under the midpoint `(sx, sy)` anchored.
 */
export function applyPinchStep(cam: Cam, prevDist: number, nextDist: number, sx: number, sy: number): Cam {
  if (!(prevDist > 0) || !(nextDist > 0) || !Number.isFinite(prevDist) || !Number.isFinite(nextDist)) return cam;
  const zoom = Math.min(64, Math.max(0.02, cam.zoom * (nextDist / prevDist)));
  const w = toWorld(cam, sx, sy);
  return { zoom, x: sx - w.x * zoom, y: sy - w.y * zoom };
}
