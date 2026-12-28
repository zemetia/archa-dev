import { useEffect, type RefObject } from 'react';
import { useStore } from '../lib/store';
import { applyPinchMove, createPinchTracker } from './wheel';

/**
 * Two-finger pinch/pan on a touch screen. A trackpad pinch arrives as ctrl+wheel (see the wheel handler);
 * fingers on the glass arrive as pointer events, which would otherwise start two tool gestures.
 *
 * The second finger is swallowed (so no tool sees it), the first finger's gesture is cancelled, and
 * the camera follows the fingers until one lifts.
 */
export function usePinchZoom(wrap: RefObject<HTMLElement | null>, cancelGesture: () => void): void {
  useEffect(() => {
    const el = wrap.current;
    if (!el) return;
    const tracker = createPinchTracker();
    const local = (e: PointerEvent) => {
      const r = el.getBoundingClientRect();
      return { x: e.clientX - r.left, y: e.clientY - r.top };
    };
    const down = (e: PointerEvent) => {
      if (e.pointerType !== 'touch') return;
      const { x, y } = local(e);
      if (tracker.down(e.pointerId, x, y)) {
        cancelGesture();
        e.stopPropagation();
      }
    };
    const move = (e: PointerEvent) => {
      if (e.pointerType !== 'touch') return;
      const { x, y } = local(e);
      const step = tracker.move(e.pointerId, x, y);
      if (!tracker.active) return;
      e.stopPropagation();
      if (step) useStore.setState((s) => ({ camera: applyPinchMove(s.camera, step) }));
    };
    const up = (e: PointerEvent) => {
      if (e.pointerType !== 'touch') return;
      const wasPinch = tracker.active;
      tracker.up(e.pointerId);
      if (wasPinch) e.stopPropagation();
    };
    el.addEventListener('pointerdown', down, true);
    el.addEventListener('pointermove', move, true);
    el.addEventListener('pointerup', up, true);
    el.addEventListener('pointercancel', up, true);
    return () => {
      el.removeEventListener('pointerdown', down, true);
      el.removeEventListener('pointermove', move, true);
      el.removeEventListener('pointerup', up, true);
      el.removeEventListener('pointercancel', up, true);
    };
    // The handlers read the latest gesture canceller through the ref-like closure below.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
}
