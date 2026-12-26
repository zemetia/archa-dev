// Bench-only probe: counts FrameBitmapCache hits/misses/evictions without touching product code,
// so the same harness runs on BEFORE (no canvasCacheStats export) and AFTER. `evictions` is
// undefined on bases whose cache does not count them (BEFORE) and reported as 'n/a'.
import { FrameBitmapCache } from '@archa/render';

type Inst = {
  hits: number;
  misses: number;
  evictions?: number;
  stats?: () => { entries: number; mb: number };
};
let inst: Inst | null = null;
const origGet = FrameBitmapCache.prototype.get;
FrameBitmapCache.prototype.get = function (this: Inst, ...a: Parameters<typeof origGet>) {
  inst = this;
  return (origGet as (...x: unknown[]) => unknown).apply(this, a) as ReturnType<typeof origGet>;
};
export const cacheProbe = () => ({
  hits: inst?.hits ?? 0,
  misses: inst?.misses ?? 0,
  evictions: inst?.evictions,
  entries: inst?.stats?.().entries ?? -1,
  mb: inst?.stats?.().mb ?? -1,
});

// Thumbnail pipeline proxy: every encode of a bitmap to PNG/blob counts as one thumbnail (re)render.
export const thumbCounter = { encodes: 0 };
for (const [proto, name] of [
  [HTMLCanvasElement.prototype, 'toBlob'],
  [HTMLCanvasElement.prototype, 'toDataURL'],
  [OffscreenCanvas.prototype, 'convertToBlob'],
] as const) {
  const o = (proto as unknown as Record<string, (...a: unknown[]) => unknown>)[name]!;
  (proto as unknown as Record<string, unknown>)[name] = function (this: unknown, ...a: unknown[]) {
    thumbCounter.encodes++;
    return o.apply(this, a);
  };
}
