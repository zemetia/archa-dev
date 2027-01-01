import type { Aspect } from '@archa/bindings';
import { MAX_VFOV, REFERENCE_RATIO, REFERENCE_VFOV } from './types';

export interface AspectPreset {
  readonly label: string;
  /** What the ratio is typically used for. */
  readonly useName: string;
  readonly aspect: Aspect;
}

export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface PixelSize {
  width: number;
  height: number;
}

/** Export side bounds, kept in sync with `crates/common/archa-video/src/aspect.rs`. */
export const MIN_SIDE = 64;
export const MAX_SIDE = 4096;

export const ASPECT_PRESETS: ReadonlyArray<AspectPreset> = [
  { label: '9:16', useName: 'Reels', aspect: { width: 9, height: 16 } },
  { label: '4:5', useName: 'Feed', aspect: { width: 4, height: 5 } },
  { label: '3:4', useName: 'Portrait', aspect: { width: 3, height: 4 } },
  { label: '1:1', useName: 'Square', aspect: { width: 1, height: 1 } },
  { label: '4:3', useName: 'Classic', aspect: { width: 4, height: 3 } },
  { label: '16:9', useName: 'YouTube', aspect: { width: 16, height: 9 } },
  { label: '21:9', useName: 'Cinematic', aspect: { width: 21, height: 9 } },
];

const POSITIVE_INT = /^\d+$/;

function gcd(a: number, b: number): number {
  let x = Math.abs(Math.trunc(a));
  let y = Math.abs(Math.trunc(b));
  while (y !== 0) {
    const next = x % y;
    x = y;
    y = next;
  }
  return x || 1;
}

function even(value: number): number {
  const n = Math.trunc(value);
  return n - (n % 2);
}

/** Parses `"9:16"` or `"1920x1080"` into positive integers; returns null on invalid input. */
export function parseAspect(text: string): Aspect | null {
  const trimmed = text.trim();
  const match = /^([^:xX]+)[:xX]([^:xX]+)$/.exec(trimmed);
  if (!match || match[1] === undefined || match[2] === undefined) return null;
  const wText = match[1].trim();
  const hText = match[2].trim();
  if (!POSITIVE_INT.test(wText) || !POSITIVE_INT.test(hText)) return null;
  const width = Number.parseInt(wText, 10);
  const height = Number.parseInt(hText, 10);
  if (!Number.isSafeInteger(width) || !Number.isSafeInteger(height) || width <= 0 || height <= 0) {
    return null;
  }
  return { width, height };
}

export function aspectRatio(aspect: Aspect): number {
  return aspect.width / aspect.height;
}

/** Reduced ratio label such as `"16:9"`. */
export function aspectLabel(aspect: Aspect): string {
  const divisor = gcd(aspect.width, aspect.height);
  return `${aspect.width / divisor}:${aspect.height / divisor}`;
}

/** Largest rectangle matching `aspect`, centered inside `(boxWidth, boxHeight)` minus `padding`. */
export function fitRect(aspect: Aspect, boxWidth: number, boxHeight: number, padding = 0): Rect {
  const innerW = Math.max(0, boxWidth - padding * 2);
  const innerH = Math.max(0, boxHeight - padding * 2);
  if (innerW === 0 || innerH === 0) {
    return { x: boxWidth / 2, y: boxHeight / 2, width: 0, height: 0 };
  }
  const ratio = aspectRatio(aspect);
  const wider = innerW / innerH > ratio;
  const width = wider ? innerH * ratio : innerW;
  const height = wider ? innerH : innerW / ratio;
  return {
    x: (boxWidth - width) / 2,
    y: (boxHeight - height) / 2,
    width,
    height,
  };
}

/**
 * Vertical field of view (degrees) for a given frame ratio.
 * Keeps `REFERENCE_VFOV` for wide frames (>= 16:9) and preserves the 16:9 horizontal FOV on
 * narrower frames, clamped to `MAX_VFOV`.
 */
export function vfovFor(ratio: number): number {
  if (ratio >= REFERENCE_RATIO) return REFERENCE_VFOV;
  const safeRatio = Math.max(ratio, Number.EPSILON);
  const refVfovRad = (REFERENCE_VFOV * Math.PI) / 180;
  const halfHfovTan = Math.tan(refVfovRad / 2) * REFERENCE_RATIO;
  const vfovDeg = (2 * Math.atan(halfHfovTan / safeRatio) * 180) / Math.PI;
  return Math.min(MAX_VFOV, vfovDeg);
}

/**
 * Pixel size with short side equal to `shortSide` (clamped to `MIN_SIDE..MAX_SIDE`), rounded and
 * made even for H.264. When the long side would pass `MAX_SIDE` the whole frame is scaled down.
 * Mirrors `Aspect::pixels` in `crates/common/archa-video/src/aspect.rs`.
 */
export function exportSize(aspect: Aspect, shortSide: number): PixelSize | null {
  const ratio = aspectRatio(aspect);
  if (!Number.isFinite(ratio) || ratio <= 0) return null;
  const longRatio = Math.max(ratio, 1 / ratio);
  const short = Math.min(MAX_SIDE / longRatio, Math.min(MAX_SIDE, Math.max(MIN_SIDE, shortSide)));
  const rawW = ratio >= 1 ? Math.round(short * ratio) : Math.round(short);
  const rawH = ratio >= 1 ? Math.round(short) : Math.round(short / ratio);
  const width = even(rawW);
  const height = even(rawH);
  if (width < MIN_SIDE || height < MIN_SIDE || width > MAX_SIDE || height > MAX_SIDE) {
    return null;
  }
  return { width, height };
}
