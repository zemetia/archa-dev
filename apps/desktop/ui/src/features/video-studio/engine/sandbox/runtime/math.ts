import { HOME_POSITION, MAX_VFOV, REFERENCE_RATIO, REFERENCE_VFOV } from '../../types';

export type EasingName = 'linear' | 'easeIn' | 'easeOut' | 'easeInOut' | 'cubic' | 'expo';

export function clamp(x: number, a: number, b: number): number {
  if (x < a) return a;
  if (x > b) return b;
  return x;
}

export function lerp(a: number, b: number, x: number): number {
  return a + (b - a) * x;
}

export const ease: Record<EasingName, (x: number) => number> = {
  linear: (x) => clamp(x, 0, 1),
  easeIn: (x) => {
    const t = clamp(x, 0, 1);
    return t * t;
  },
  easeOut: (x) => {
    const t = clamp(x, 0, 1);
    return 1 - (1 - t) * (1 - t);
  },
  easeInOut: (x) => {
    const t = clamp(x, 0, 1);
    return t < 0.5 ? 2 * t * t : 1 - (-2 * t + 2) ** 2 / 2;
  },
  cubic: (x) => {
    const t = clamp(x, 0, 1);
    return t < 0.5 ? 4 * t * t * t : 1 - (-2 * t + 2) ** 3 / 2;
  },
  expo: (x) => {
    const t = clamp(x, 0, 1);
    if (t === 0) return 0;
    if (t === 1) return 1;
    return t < 0.5 ? 2 ** (20 * t - 10) / 2 : (2 - 2 ** (-20 * t + 10)) / 2;
  },
};

/**
 * Stateless deterministic integer hash returning a value in `[0, 1)`.
 * Same input always yields the exact same output.
 */
function hash32(n: number): number {
  let x = Math.imul(n | 0, 0x27d4eb2d);
  x = x ^ (x >>> 15);
  x = Math.imul(x, 0x85ebca6b);
  x = x ^ (x >>> 13);
  x = Math.imul(x, 0xc2b2ae35);
  x = x ^ (x >>> 16);
  return (x >>> 0) / 0x100000000;
}

/**
 * Returns a stateless deterministic PRNG function seeded by `seed`.
 * Supports any numeric `n` (integers or floats, positive or negative).
 */
export function createRand(seed: number): (n: number) => number {
  const s = seed | 0;
  return (n: number) => {
    const input = Number.isInteger(n) ? (n | 0) : Math.imul(Math.floor(n * 4096), 0x9e3779b1);
    return hash32(input ^ Math.imul(s + 1, 0x9e3779b9));
  };
}

/** Default stateless deterministic hash (seed 0). */
export const rand: (n: number) => number = createRand(0);

function hash3(ix: number, iy: number, iz: number): number {
  const h =
    Math.imul(ix | 0, 374761393) ^
    Math.imul(iy | 0, 668265263) ^
    Math.imul(iz | 0, 2147483647);
  return hash32(h);
}

function fade(t: number): number {
  return t * t * (3 - 2 * t);
}

/**
 * Smooth deterministic value noise in 1 to 3 dimensions, returning values in `[0, 1)`.
 */
export function noise(x: number, y = 0, z = 0): number {
  const ix = Math.floor(x);
  const iy = Math.floor(y);
  const iz = Math.floor(z);

  const fx = fade(x - ix);
  const fy = fade(y - iy);
  const fz = fade(z - iz);

  const n000 = hash3(ix, iy, iz);
  const n100 = hash3(ix + 1, iy, iz);
  const n010 = hash3(ix, iy + 1, iz);
  const n110 = hash3(ix + 1, iy + 1, iz);
  const n001 = hash3(ix, iy, iz + 1);
  const n101 = hash3(ix + 1, iy, iz + 1);
  const n011 = hash3(ix, iy + 1, iz + 1);
  const n111 = hash3(ix + 1, iy + 1, iz + 1);

  const nx00 = lerp(n000, n100, fx);
  const nx10 = lerp(n010, n110, fx);
  const nx01 = lerp(n001, n101, fx);
  const nx11 = lerp(n011, n111, fx);

  const nxy0 = lerp(nx00, nx10, fy);
  const nxy1 = lerp(nx01, nx11, fy);

  return lerp(nxy0, nxy1, fz);
}

/**
 * Aspect-adapted vertical FOV (degrees): preserves the horizontal FOV of the 16:9
 * reference camera (`REFERENCE_VFOV` = 40 deg), clamped to `MAX_VFOV` (100 deg).
 */
export function vfovFor(aspect: number): number {
  const safeAspect = Math.max(0.01, aspect);
  const refRad = (REFERENCE_VFOV * Math.PI) / 180;
  const tanHalfH = Math.tan(refRad / 2) * REFERENCE_RATIO;
  const vfov = (2 * Math.atan(tanHalfH / safeAspect) * 180) / Math.PI;
  return Math.min(vfov, MAX_VFOV);
}

/**
 * Computes the world width/height of a 2.5D plane at `layerZ` so it fills the
 * visible camera frame (scaled up by the perspective factor for deeper layers).
 */
export function layerFrameSize(
  cameraFovDeg: number,
  aspect: number,
  layerZ: number,
  cameraZ = HOME_POSITION[2],
): { width: number; height: number } {
  const refDist = Math.max(0.1, Math.abs(cameraZ));
  const halfFovRad = (cameraFovDeg * Math.PI) / 360;
  const baseHeight = 2 * refDist * Math.tan(halfFovRad);
  const baseWidth = baseHeight * Math.max(0.01, aspect);
  const layerDist = Math.max(0.1, cameraZ - layerZ);
  const factor = layerDist / refDist;
  return { width: baseWidth * factor, height: baseHeight * factor };
}
