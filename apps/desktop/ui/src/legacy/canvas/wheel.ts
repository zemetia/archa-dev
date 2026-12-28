import { toWorld } from '../lib/geometry';

type Cam = { x: number; y: number; zoom: number };

/** One wheel event reduced to what moves the camera (pointer position is canvas-relative). */
export type WheelStep = {
  zoom: boolean;
  dx: number;
  dy: number;
  deltaMode: number;
  sx: number;
  sy: number;
};

/** Camera after one wheel step: ctrl/meta zooms about the pointer, otherwise the wheel pans. */
export function applyWheelStep(cam: Cam, e: WheelStep): Cam {
  if (e.zoom) {
    const zoom = Math.min(
      64,
      Math.max(0.02, cam.zoom * Math.exp(-e.dy * 0.0025 * (e.deltaMode ? 30 : 1))),
    );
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
export function applyPinchStep(
  cam: Cam,
  prevDist: number,
  nextDist: number,
  sx: number,
  sy: number,
): Cam {
  if (
    !(prevDist > 0) ||
    !(nextDist > 0) ||
    !Number.isFinite(prevDist) ||
    !Number.isFinite(nextDist)
  )
    return cam;
  const zoom = Math.min(64, Math.max(0.02, cam.zoom * (nextDist / prevDist)));
  const w = toWorld(cam, sx, sy);
  return { zoom, x: sx - w.x * zoom, y: sy - w.y * zoom };
}

type Pt = { x: number; y: number };
/** One move of a two-finger gesture: how far apart the fingers were / are, and where their midpoint was / is. */
export type PinchMove = { prevDist: number; nextDist: number; prevMid: Pt; nextMid: Pt };

/** Camera after a two-finger move: zooms by the change in finger distance and follows the midpoint (pinch + pan). */
export function applyPinchMove(cam: Cam, m: PinchMove): Cam {
  const zoomed = applyPinchStep(cam, m.prevDist, m.nextDist, m.prevMid.x, m.prevMid.y);
  return {
    ...zoomed,
    x: zoomed.x + (m.nextMid.x - m.prevMid.x),
    y: zoomed.y + (m.nextMid.y - m.prevMid.y),
  };
}

/**
 * Follows the touch pointers of a canvas. With two fingers down, each `move` reports the pinch step since the
 * previous one; with fewer it reports nothing, so a single finger keeps acting as a pointer.
 */
export function createPinchTracker() {
  const pts = new Map<number, Pt>();
  const measure = () => {
    const [a, b] = [...pts.values()] as [Pt, Pt];
    return {
      dist: Math.hypot(a.x - b.x, a.y - b.y),
      mid: { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 },
    };
  };
  return {
    /** Registers a finger; returns `true` when this is the second one (a pinch begins). */
    down(id: number, x: number, y: number): boolean {
      pts.set(id, { x, y });
      return pts.size === 2;
    },
    move(id: number, x: number, y: number): PinchMove | null {
      if (!pts.has(id)) return null;
      if (pts.size !== 2) {
        pts.set(id, { x, y });
        return null;
      }
      const before = measure();
      pts.set(id, { x, y });
      const after = measure();
      return {
        prevDist: before.dist,
        nextDist: after.dist,
        prevMid: before.mid,
        nextMid: after.mid,
      };
    },
    up(id: number): void {
      pts.delete(id);
    },
    get active(): boolean {
      return pts.size >= 2;
    },
    get size(): number {
      return pts.size;
    },
  };
}
