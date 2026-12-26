import { useEffect, useLayoutEffect, useRef } from 'react';
import { useStore } from '../../lib/store';
import { cursorAlive, drawCursors } from '../cursors';

/**
 * Isolated canvas overlay that animates one labeled cursor per active agent session
 * without repainting the main design canvas every frame.
 */
export function AgentCursorOverlay({ size }: { size: { width: number; height: number } }) {
  const layerRef = useRef<HTMLCanvasElement>(null);
  const cursors = useStore((s) => s.cursors);
  const runs = useStore((s) => s.runs);
  const agents = useStore((s) => s.agents);

  useLayoutEffect(() => {
    const el = layerRef.current;
    if (!el) return;
    const dpr = window.devicePixelRatio || 1;
    const w = Math.round(size.width * dpr);
    const h = Math.round(size.height * dpr);
    if (el.width !== w) el.width = w;
    if (el.height !== h) el.height = h;
    el.style.width = `${size.width}px`;
    el.style.height = `${size.height}px`;
  }, [size]);

  useEffect(() => {
    let raf = 0;
    const tick = () => {
      const el = layerRef.current;
      if (!el) return;
      const st = useStore.getState();
      const dpr = window.devicePixelRatio || 1;
      const ctx = el.getContext('2d');
      if (!ctx) return;
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.clearRect(0, 0, size.width, size.height);
      const now = performance.now();
      const working = new Set([
        ...Object.values(st.runs).map((r) => r.persona),
        ...st.agents.map((a) => a.name),
      ]);
      const all = Object.values(st.cursors);
      const alive = all.filter((c) => cursorAlive(c, now, working.has(c.name)));
      if (alive.length !== all.length) {
        useStore.setState({ cursors: Object.fromEntries(alive.map((c) => [c.id, c])) });
      }
      drawCursors(ctx, st.camera, alive, working, now);
      if (alive.length) raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [cursors, runs, agents, size]);

  return <canvas ref={layerRef} className="pointer-events-none absolute inset-0" />;
}
