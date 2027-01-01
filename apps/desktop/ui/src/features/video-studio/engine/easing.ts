import cameraPresets from '@video-data/camera-presets.json';

export type EasingId = 'linear' | 'easeIn' | 'easeOut' | 'easeInOut' | 'cubic' | 'expo';

export type EasingFn = (x: number) => number;

function clamp01(x: number): number {
  if (x <= 0) return 0;
  if (x >= 1) return 1;
  return x;
}

export const easingFns: Readonly<Record<EasingId, EasingFn>> = {
  linear: (x) => x,
  easeIn: (x) => x * x,
  easeOut: (x) => 1 - (1 - x) * (1 - x),
  easeInOut: (x) => (x < 0.5 ? 2 * x * x : 1 - (-2 * x + 2) ** 2 / 2),
  cubic: (x) => (x < 0.5 ? 4 * x * x * x : 1 - (-2 * x + 2) ** 3 / 2),
  expo: (x) => {
    if (x === 0) return 0;
    if (x === 1) return 1;
    return x < 0.5 ? 2 ** (20 * x - 10) / 2 : (2 - 2 ** (-20 * x + 10)) / 2;
  },
};

export const EASING_IDS: ReadonlyArray<EasingId> = cameraPresets.easings as EasingId[];

export function isEasingId(id: string): id is EasingId {
  return Object.hasOwn(easingFns, id);
}

/** Evaluates an easing curve with `x` clamped to `[0, 1]`. Unknown ids fall back to `easeInOut`. */
export function ease(id: string, x: number): number {
  const fn = isEasingId(id) ? easingFns[id] : easingFns.easeInOut;
  return fn(clamp01(x));
}
