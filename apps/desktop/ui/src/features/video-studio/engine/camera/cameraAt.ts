import { ease } from '../easing';
import { type CameraPose, type CameraSpec, HOME_POSITION, HOME_TARGET } from '../types';
import { PRESETS, presetEntry } from './presets';

const DEFAULT_POSE: CameraPose = {
  position: HOME_POSITION,
  target: HOME_TARGET,
  roll: 0,
  fovScale: 1,
  focus: 0.5,
  aperture: 0,
};

/**
 * Computes the camera pose at `localT` seconds into a shot of length `duration`.
 * Pure and deterministic; unknown presets fall back to `HOME_POSITION` without throwing.
 */
export function cameraAt(camera: CameraSpec, localT: number, duration: number): CameraPose {
  const fn = Object.hasOwn(PRESETS, camera.preset) ? PRESETS[camera.preset] : undefined;
  if (!fn) {
    return {
      ...DEFAULT_POSE,
      position: [...HOME_POSITION],
      target: [...HOME_TARGET],
    };
  }
  const rawProgress = duration > 0 ? (localT / duration) * camera.speed : 0;
  const p = ease(camera.easing, rawProgress);
  const entry = presetEntry(camera.preset);
  const extra: Record<string, number> = {
    ...(entry?.extra ?? {}),
    ...camera.extra,
  };
  const override = fn({
    p,
    localT,
    duration,
    speed: camera.speed,
    d: camera.distance,
    extra,
  });
  return {
    ...DEFAULT_POSE,
    ...override,
  };
}
