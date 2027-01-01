export type Point = readonly [number, number];

/** Perpendicular-free vertical distance of `p` from the line `a`-`b` (time is the x axis). */
function deviation(p: Point, a: Point, b: Point): number {
  const span = b[0] - a[0];
  if (span <= 0) return Math.abs(p[1] - a[1]);
  const along = a[1] + ((b[1] - a[1]) * (p[0] - a[0])) / span;
  return Math.abs(p[1] - along);
}

/** Ramer-Douglas-Peucker on a curve sorted by time: keeps the end points and every point that bends more than `epsilon`. */
export function simplifyCurve(points: readonly Point[], epsilon: number): Point[] {
  const n = points.length;
  if (n <= 2) return points.slice();
  const keep = new Array<boolean>(n).fill(false);
  keep[0] = true;
  keep[n - 1] = true;
  const stack: [number, number][] = [[0, n - 1]];
  while (stack.length > 0) {
    const range = stack.pop();
    if (!range) break;
    const [lo, hi] = range;
    const a = points[lo];
    const b = points[hi];
    if (!a || !b) continue;
    let worst = -1;
    let worstAt = -1;
    for (let i = lo + 1; i < hi; i += 1) {
      const p = points[i];
      if (!p) continue;
      const d = deviation(p, a, b);
      if (d > worst) {
        worst = d;
        worstAt = i;
      }
    }
    if (worst > epsilon && worstAt > 0) {
      keep[worstAt] = true;
      stack.push([lo, worstAt], [worstAt, hi]);
    }
  }
  return points.filter((_, i) => keep[i]);
}

/** Simplifies until at most `maxPoints` remain (doubles the tolerance each round). */
export function simplifyTo(points: readonly Point[], epsilon: number, maxPoints: number): Point[] {
  let eps = epsilon;
  let out = simplifyCurve(points, eps);
  while (out.length > maxPoints && eps < 4) {
    eps *= 2;
    out = simplifyCurve(points, eps);
  }
  return out.length > maxPoints ? out.slice(0, maxPoints) : out;
}
