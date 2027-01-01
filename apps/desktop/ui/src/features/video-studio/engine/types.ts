import type { CameraSpec, ParamValue, Shot, VideoSpec } from '@archa/bindings';

export type { CameraSpec, ParamValue, Shot, VideoSpec };
export type Vec3 = readonly [number, number, number];

/**
 * World conventions every module shares: the subject sits around the origin (about 2 units tall), the camera's
 * home is `HOME_POSITION` looking at `HOME_TARGET`, and 16:9 is the reference frame for the field of view.
 */
export const HOME_POSITION: Vec3 = [0, 0, 6];
export const HOME_TARGET: Vec3 = [0, 0, 0];
/** Vertical field of view (degrees) at the reference ratio 16:9. */
export const REFERENCE_VFOV = 40;
export const REFERENCE_RATIO = 16 / 9;
export const MAX_VFOV = 100;

/** Camera state at one instant, computed from a shot's `CameraSpec` (pure, no three.js). */
export interface CameraPose {
  position: Vec3;
  target: Vec3;
  /** Roll around the view axis, radians. */
  roll: number;
  /** Multiplier on the aspect-adapted vertical FOV (push-in squeezes it). */
  fovScale: number;
  /** Depth of field: where the focus plane sits (0 = near, 1 = far) and how strong the blur is (0 = off). */
  focus: number;
  aperture: number;
}

export interface ShotSlot {
  index: number;
  shot: Shot;
  /** Seconds from the start of the video. */
  start: number;
}

/** Where a global time falls: which shot and the time inside it. */
export interface TimeLocation {
  index: number;
  localT: number;
}

export type ParamMap = Record<string, number | string>;
