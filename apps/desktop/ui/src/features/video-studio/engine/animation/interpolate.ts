import type { Keyframe, ParamValue } from '@archa/bindings';
import { ease } from '../easing';

const HEX_COLOR_RE = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i;

function parseHexColor(value: string): [number, number, number] | null {
  const match = HEX_COLOR_RE.exec(value);
  if (!match) return null;
  const r = Number.parseInt(match[1] ?? '', 16);
  const g = Number.parseInt(match[2] ?? '', 16);
  const b = Number.parseInt(match[3] ?? '', 16);
  return [r, g, b];
}

function toHexByte(n: number): string {
  const clamped = Math.max(0, Math.min(255, Math.round(n)));
  return clamped.toString(16).padStart(2, '0');
}

function lerpColor(a: [number, number, number], b: [number, number, number], p: number): string {
  const r = a[0] + (b[0] - a[0]) * p;
  const g = a[1] + (b[1] - a[1]) * p;
  const bl = a[2] + (b[2] - a[2]) * p;
  return `#${toHexByte(r)}${toHexByte(g)}${toHexByte(bl)}`;
}

/**
 * Evaluates sorted keyframes at clip-relative time `tc`.
 * Holds the first/last value outside the range; uses the left keyframe's easing between points.
 */
export function valueAt(
  keyframes: readonly Keyframe[],
  tc: number,
  fallback: ParamValue,
): ParamValue {
  if (keyframes.length === 0) return fallback;
  const first = keyframes[0];
  if (!first) return fallback;
  if (tc <= first.t) return first.value;

  const last = keyframes[keyframes.length - 1];
  if (!last) return fallback;
  if (tc >= last.t) return last.value;

  for (let i = 0; i < keyframes.length - 1; i += 1) {
    const left = keyframes[i];
    const right = keyframes[i + 1];
    if (!left || !right) continue;
    if (tc < left.t || tc > right.t) continue;
    const span = right.t - left.t;
    if (span <= 0) return left.value;
    const p = ease(left.easing, (tc - left.t) / span);

    if (typeof left.value === 'number' && typeof right.value === 'number') {
      return left.value + (right.value - left.value) * p;
    }
    if (typeof left.value === 'string' && typeof right.value === 'string') {
      const ca = parseHexColor(left.value);
      const cb = parseHexColor(right.value);
      if (ca && cb) return lerpColor(ca, cb, p);
      return left.value;
    }
    return left.value;
  }

  return last.value;
}

export function numberAt(keyframes: readonly Keyframe[], tc: number, fallback: number): number {
  const val = valueAt(keyframes, tc, fallback);
  return typeof val === 'number' && Number.isFinite(val) ? val : fallback;
}

export function colorAt(keyframes: readonly Keyframe[], tc: number, fallback: string): string {
  const val = valueAt(keyframes, tc, fallback);
  return typeof val === 'string' ? val : fallback;
}
