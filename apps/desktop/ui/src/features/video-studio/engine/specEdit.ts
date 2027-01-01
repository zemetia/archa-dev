import type { Aspect } from '@archa/bindings';
import { listPresets } from './camera';
import { retimeShot } from './clips';
import { isEasingId } from './easing';
import { resolutionError } from './format';
import type { CameraSpec, ParamValue, Shot, VideoSpec } from './types';

const ALLOWED_FPS: ReadonlySet<number> = new Set([24, 30, 60]);
const HEX_COLOR = /^#[0-9a-fA-F]{6}$/;
const MIN_DURATION = 0.5;
const MAX_DURATION = 60;
const MIN_CAMERA_FACTOR = 0.1;
const MAX_CAMERA_FACTOR = 3;

const PRESET_IDS: ReadonlySet<string> = new Set(listPresets().map((p) => p.id));

function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}

function updateShot(spec: VideoSpec, shotId: string, updater: (shot: Shot) => Shot): VideoSpec {
  const index = spec.shots.findIndex((shot) => shot.id === shotId);
  if (index === -1) return spec;
  const current = spec.shots[index];
  if (!current) return spec;
  const next = updater(current);
  if (next === current) return spec;
  const shots = spec.shots.slice();
  shots[index] = next;
  return { ...spec, shots };
}

export function setAspect(spec: VideoSpec, aspect: Aspect): VideoSpec {
  return { ...spec, aspect: { width: aspect.width, height: aspect.height } };
}

export function setResolution(spec: VideoSpec, resolution: number): VideoSpec {
  if (resolutionError(resolution) !== null) return spec;
  return { ...spec, resolution };
}

/** Sets ratio and resolution together (free-size edits). */
export function setFormat(spec: VideoSpec, aspect: Aspect, resolution: number): VideoSpec {
  if (resolutionError(resolution) !== null) return spec;
  return { ...spec, aspect: { width: aspect.width, height: aspect.height }, resolution };
}

export function setFps(spec: VideoSpec, fps: number): VideoSpec {
  if (!ALLOWED_FPS.has(fps)) return spec;
  return { ...spec, fps };
}

export function setShotDuration(spec: VideoSpec, shotId: string, seconds: number): VideoSpec {
  if (!Number.isFinite(seconds)) return spec;
  const duration = clamp(seconds, MIN_DURATION, MAX_DURATION);
  // The clips that play the whole shot follow its new length and later clips on their track shift (ripple).
  return retimeShot(spec, shotId, duration);
}

export function setShotCamera(
  spec: VideoSpec,
  shotId: string,
  patch: Partial<CameraSpec>,
): VideoSpec {
  return updateShot(spec, shotId, (shot) => {
    const camera: CameraSpec = { ...shot.camera };
    if (patch.preset !== undefined && PRESET_IDS.has(patch.preset)) {
      camera.preset = patch.preset;
    }
    if (patch.easing !== undefined && isEasingId(patch.easing)) {
      camera.easing = patch.easing;
    }
    if (patch.speed !== undefined && Number.isFinite(patch.speed)) {
      camera.speed = clamp(patch.speed, MIN_CAMERA_FACTOR, MAX_CAMERA_FACTOR);
    }
    if (patch.distance !== undefined && Number.isFinite(patch.distance)) {
      camera.distance = clamp(patch.distance, MIN_CAMERA_FACTOR, MAX_CAMERA_FACTOR);
    }
    if (patch.extra !== undefined) {
      camera.extra = { ...patch.extra };
    }
    return { ...shot, camera };
  });
}

export function setCameraExtra(
  spec: VideoSpec,
  shotId: string,
  key: string,
  value: number,
): VideoSpec {
  if (!Number.isFinite(value)) return spec;
  return updateShot(spec, shotId, (shot) => ({
    ...shot,
    camera: {
      ...shot.camera,
      extra: { ...shot.camera.extra, [key]: value },
    },
  }));
}

export function setParam(
  spec: VideoSpec,
  shotId: string,
  key: string,
  value: ParamValue,
): VideoSpec {
  return updateShot(spec, shotId, (shot) => {
    const paramIndex = shot.params.findIndex((p) => p.key === key);
    if (paramIndex === -1) return shot;
    const param = shot.params[paramIndex];
    if (!param) return shot;
    let nextValue: ParamValue;
    if (typeof param.value === 'number') {
      if (typeof value !== 'number' || !Number.isFinite(value)) return shot;
      let clamped = value;
      if (param.min !== undefined) clamped = Math.max(param.min, clamped);
      if (param.max !== undefined) clamped = Math.min(param.max, clamped);
      nextValue = clamped;
    } else {
      if (typeof value !== 'string' || !HEX_COLOR.test(value)) return shot;
      nextValue = value;
    }
    const params = shot.params.slice();
    params[paramIndex] = { ...param, value: nextValue };
    return { ...shot, params };
  });
}

export function renameShot(spec: VideoSpec, shotId: string, title: string): VideoSpec {
  return updateShot(spec, shotId, (shot) => ({ ...shot, title }));
}

export function removeShot(spec: VideoSpec, shotId: string): VideoSpec {
  const index = spec.shots.findIndex((shot) => shot.id === shotId);
  if (index === -1) return spec;
  const shots = spec.shots.filter((shot) => shot.id !== shotId);
  const tracks = spec.tracks.map((track) => ({
    ...track,
    clips: track.clips.filter((clip) => clip.shotId !== shotId),
  }));
  return { ...spec, shots, tracks };
}

function assetNameFor(file: string, taken: ReadonlySet<string>): string {
  const base = file.split(/[\\/]/).pop() ?? file;
  const stem = base.replace(/\.[^.]+$/, '');
  const clean =
    stem
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, '-')
      .replace(/^-+|-+$/g, '') || 'picture';
  if (!taken.has(clean)) return clean;
  let n = 2;
  while (taken.has(`${clean}-${n}`)) n += 1;
  return `${clean}-${n}`;
}

/**
 * Adds an asset-library picture to a shot (`ctx.assets[name]`). The name comes from the file name and is unique in the
 * shot; the same file is never added twice. 2.5D shots start the layer at mid depth.
 */
export function addShotAsset(spec: VideoSpec, shotId: string, file: string): VideoSpec {
  return updateShot(spec, shotId, (shot) => {
    if (shot.assets.some((a) => a.file === file)) return shot;
    const name = assetNameFor(file, new Set(shot.assets.map((a) => a.name)));
    const ref = spec.style === '2.5d' ? { name, file, depth: 0.5 } : { name, file };
    return { ...shot, assets: [...shot.assets, ref] };
  });
}
