import { describe, expect, it } from 'vitest';
import {
  applyPinchMove,
  applyPinchStep,
  applyWheelStep,
  createPinchTracker,
  foldWheelSteps,
  type WheelStep,
} from './wheel';

const cam = { x: 40, y: 80, zoom: 0.5 };
const pan = (dx: number, dy: number): WheelStep => ({
  zoom: false,
  dx,
  dy,
  deltaMode: 0,
  sx: 300,
  sy: 200,
});
const zoom = (dy: number, sx = 300, sy = 200): WheelStep => ({
  zoom: true,
  dx: 0,
  dy,
  deltaMode: 0,
  sx,
  sy,
});

describe('wheel steps', () => {
  it('pans by the wheel delta', () => {
    expect(applyWheelStep(cam, pan(10, 25))).toEqual({ x: 30, y: 55, zoom: 0.5 });
  });

  it('zooms about the pointer: the world point under it stays put', () => {
    const next = applyWheelStep(cam, zoom(-120));
    expect(next.zoom).toBeGreaterThan(cam.zoom);
    const before = { x: (300 - cam.x) / cam.zoom, y: (200 - cam.y) / cam.zoom };
    const after = { x: (300 - next.x) / next.zoom, y: (200 - next.y) / next.zoom };
    expect(after.x).toBeCloseTo(before.x, 6);
    expect(after.y).toBeCloseTo(before.y, 6);
  });

  it('clamps zoom to 0.02..64', () => {
    expect(applyWheelStep({ ...cam, zoom: 60 }, zoom(-4000)).zoom).toBe(64);
    expect(applyWheelStep({ ...cam, zoom: 0.03 }, zoom(4000)).zoom).toBe(0.02);
  });

  it('folding a frame of mixed events equals applying them one by one', () => {
    const steps = [pan(5, 0), zoom(-30, 100, 100), pan(0, 12), zoom(45, 700, 400), pan(-3, 8)];
    let one = cam;
    for (const s of steps) one = applyWheelStep(one, s);
    expect(foldWheelSteps(cam, steps)).toEqual(one);
  });

  it('supports trackpad 2-finger diagonal and negative delta panning', () => {
    expect(applyWheelStep(cam, pan(-18.5, 14.25))).toEqual({ x: 58.5, y: 65.75, zoom: 0.5 });
    expect(applyWheelStep(cam, pan(24, 0))).toEqual({ x: 16, y: 80, zoom: 0.5 });
  });

  it('pinch-zooms about the gesture midpoint and clamps zoom', () => {
    const zoomedIn = applyPinchStep(cam, 100, 200, 300, 200);
    expect(zoomedIn.zoom).toBeCloseTo(1.0, 6);
    const before = { x: (300 - cam.x) / cam.zoom, y: (200 - cam.y) / cam.zoom };
    const after = { x: (300 - zoomedIn.x) / zoomedIn.zoom, y: (200 - zoomedIn.y) / zoomedIn.zoom };
    expect(after.x).toBeCloseTo(before.x, 6);
    expect(after.y).toBeCloseTo(before.y, 6);
    expect(applyPinchStep({ ...cam, zoom: 50 }, 100, 300, 0, 0).zoom).toBe(64);
    expect(applyPinchStep({ ...cam, zoom: 0.05 }, 300, 10, 0, 0).zoom).toBe(0.02);
    expect(applyPinchStep(cam, 0, 100, 0, 0)).toEqual(cam);
  });
});

describe('two-finger touch pinch', () => {
  it('reports nothing for one finger, a step per move for two', () => {
    const t = createPinchTracker();
    expect(t.down(1, 100, 100)).toBe(false);
    expect(t.move(1, 110, 100)).toBeNull();
    expect(t.down(2, 200, 100)).toBe(true);
    expect(t.active).toBe(true);
    const step = t.move(2, 300, 100);
    expect(step).toEqual({
      prevDist: 90,
      nextDist: 190,
      prevMid: { x: 155, y: 100 },
      nextMid: { x: 205, y: 100 },
    });
  });

  it('stops being a pinch when a finger lifts, and ignores unknown pointers', () => {
    const t = createPinchTracker();
    t.down(1, 0, 0);
    t.down(2, 10, 0);
    t.up(2);
    expect(t.active).toBe(false);
    expect(t.move(1, 5, 5)).toBeNull();
    expect(t.move(99, 1, 1)).toBeNull();
  });

  it('zooms about the fingers and follows their midpoint', () => {
    const c = { x: 40, y: 80, zoom: 1 };
    const spread = applyPinchMove(c, {
      prevDist: 100,
      nextDist: 200,
      prevMid: { x: 300, y: 200 },
      nextMid: { x: 300, y: 200 },
    });
    expect(spread.zoom).toBe(2);
    expect((300 - spread.x) / spread.zoom).toBeCloseTo((300 - c.x) / c.zoom, 6);
    const dragged = applyPinchMove(c, {
      prevDist: 100,
      nextDist: 100,
      prevMid: { x: 300, y: 200 },
      nextMid: { x: 320, y: 190 },
    });
    expect(dragged).toEqual({ x: 60, y: 70, zoom: 1 });
  });
});
