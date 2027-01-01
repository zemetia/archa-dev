import cameraPresets from '@video-data/camera-presets.json';
import { type CameraPose, HOME_POSITION, HOME_TARGET } from '../types';

export interface PresetCatalogueEntry {
  readonly id: string;
  readonly label: string;
  readonly description: string;
  readonly extra: Readonly<Record<string, number>>;
}

export interface PresetContext {
  /** Eased progress in `[0, 1]`. */
  readonly p: number;
  /** Raw local time inside the shot, seconds. */
  readonly localT: number;
  /** Shot duration, seconds. */
  readonly duration: number;
  /** Speed multiplier. */
  readonly speed: number;
  /** Distance / travel multiplier. */
  readonly d: number;
  /** Merged preset extra values (`camera.extra` over catalogue defaults). */
  readonly extra: Readonly<Record<string, number>>;
}

export type PresetFn = (ctx: PresetContext) => Partial<CameraPose>;

const CATALOGUE: ReadonlyArray<PresetCatalogueEntry> = cameraPresets.presets.map((entry) => ({
  id: entry.id,
  label: entry.label,
  description: entry.description,
  extra: { ...entry.extra } as Record<string, number>,
}));

const CATALOGUE_BY_ID: Readonly<Record<string, PresetCatalogueEntry>> = Object.fromEntries(
  CATALOGUE.map((entry) => [entry.id, entry]),
);

const HOME_Z = HOME_POSITION[2];

function degToRad(deg: number): number {
  return (deg * Math.PI) / 180;
}

function lerp(a: number, b: number, x: number): number {
  return a + (b - a) * x;
}

function whipCurve(p: number): number {
  return p < 0.5 ? 16 * p ** 5 : 1 - (-2 * p + 2) ** 5 / 2;
}

export const PRESETS: Readonly<Record<string, PresetFn>> = {
  'dolly-in': ({ p, d }) => ({
    position: [0, 0, HOME_Z - 2.5 * d * p],
    target: HOME_TARGET,
  }),

  'dolly-out': ({ p, d }) => ({
    position: [0, 0, HOME_Z - 2.5 * d * (1 - p)],
    target: HOME_TARGET,
  }),

  orbit: ({ p, d, extra }) => {
    const degrees = extra.degrees ?? 90;
    const angle = degToRad(degrees) * d * p;
    return {
      position: [HOME_Z * Math.sin(angle), 0.6, HOME_Z * Math.cos(angle)],
      target: HOME_TARGET,
    };
  },

  crane: ({ p, d, extra }) => {
    const lift = extra.lift ?? 1;
    return {
      position: [0, lift * 1.5 * d * (2 * p - 1), HOME_Z],
      target: HOME_TARGET,
    };
  },

  'push-in': ({ p, d }) => {
    const q = p * p * p;
    return {
      position: [0, 0, HOME_Z - 3.5 * d * q],
      target: HOME_TARGET,
      fovScale: 1 - 0.15 * q,
    };
  },

  'whip-pan': ({ p, d, extra }) => {
    const degrees = (extra.degrees ?? 70) * d;
    const halfYaw = degToRad(degrees) / 2;
    const yaw = lerp(-halfYaw, halfYaw, whipCurve(p));
    return {
      position: HOME_POSITION,
      target: [Math.sin(yaw) * HOME_Z, 0, HOME_Z - Math.cos(yaw) * HOME_Z],
      roll: 0.04 * Math.sin(p * Math.PI),
    };
  },

  handheld: ({ localT, speed, d, extra }) => {
    const shake = extra.shake ?? 0.3;
    const s = localT * speed;
    const amp = shake * 0.08 * d;
    const ox =
      amp *
      ((Math.sin(s * 1.7320508) + Math.sin(s * Math.PI + 1.1) + Math.sin(s * 5.2360679 + 2.3)) /
        3);
    const oy =
      amp *
      ((Math.sin(s * 2.2360679 + 0.7) +
        Math.sin(s * 4.1231056 + 2.0) +
        Math.sin(s * 6.4031242 + 0.4)) /
        3);
    const oz =
      amp *
      ((Math.sin(s * Math.SQRT2 + 1.9) +
        Math.sin(s * 2.8284271 + 0.3) +
        Math.sin(s * 4.6904157 + 2.7)) /
        3);
    const roll =
      shake *
      0.012 *
      ((Math.sin(s * 1.6180339 + 0.5) + Math.sin(s * 3.3166248 + 1.7)) / 2);
    return {
      position: [HOME_POSITION[0] + ox, HOME_POSITION[1] + oy, HOME_POSITION[2] + oz],
      target: HOME_TARGET,
      roll,
    };
  },

  'slow-drift': ({ p, localT, speed, d }) => {
    const ts = localT * speed;
    return {
      position: [
        0.6 * d * Math.sin(0.25 * ts),
        0.2 * d * Math.sin(0.17 * ts + 1),
        HOME_Z - 0.5 * d * p,
      ],
      target: HOME_TARGET,
    };
  },

  'rack-focus': ({ p, extra }) => {
    const from = extra.from ?? 0.3;
    const to = extra.to ?? 0.8;
    return {
      position: [0, 0, lerp(HOME_Z, 5.6, p)],
      target: HOME_TARGET,
      focus: lerp(from, to, p),
      aperture: 1,
    };
  },

  'fly-through': ({ p, d, extra }) => {
    const length = extra.length ?? 6;
    const x = 0.25 * Math.sin(p * 2 * Math.PI);
    const z = HOME_Z - length * d * p;
    return {
      position: [x, 0, z],
      target: [x, 0, z - HOME_Z],
    };
  },
};

export function listPresets(): ReadonlyArray<PresetCatalogueEntry> {
  return CATALOGUE;
}

export function presetEntry(id: string): PresetCatalogueEntry | undefined {
  return CATALOGUE_BY_ID[id];
}
