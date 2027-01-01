import type { Keyframe, ParamValue, VideoSpec } from '@archa/bindings';
import { isEasingId } from '../easing';
import {
  findClipLocation,
  isStrictlyOrdered,
  isValidKeyframeValue,
  MATCH_EPS,
  MAX_KEYFRAMES_PER_PROPERTY,
  replaceClipAt,
  resolveProperty,
  TIME_EPS,
  withKeyframes,
} from './validate';

function findKeyframeIndex(kfs: readonly Keyframe[], t: number): number {
  return kfs.findIndex((k) => Math.abs(k.t - t) <= MATCH_EPS);
}

function isValidTime(t: number, duration: number): boolean {
  return Number.isFinite(t) && t >= 0 && t <= duration + TIME_EPS;
}

/**
 * Inserts a keyframe sorted by time. If one already exists within `1e-3`s, replaces its value
 * and easing while keeping the existing timestamp. Returns `spec` unchanged on invalid input.
 */
export function addKeyframe(
  spec: VideoSpec,
  clipId: string,
  property: string,
  t: number,
  value: ParamValue,
  easing: string,
): VideoSpec {
  const loc = findClipLocation(spec, clipId);
  if (!loc) return spec;
  const pspec = resolveProperty(spec, loc.clip, property);
  if (!pspec) return spec;
  if (!isValidTime(t, loc.clip.duration)) return spec;
  if (!isEasingId(easing)) return spec;
  if (!isValidKeyframeValue(pspec, value)) return spec;

  const existingMap = loc.clip.keyframes ?? {};
  const list = existingMap[property] ?? [];
  const idx = findKeyframeIndex(list, t);

  let nextList: Keyframe[];
  if (idx !== -1) {
    nextList = list.map((kf, i) => (i === idx ? { t: kf.t, value, easing } : kf));
  } else {
    if (list.length >= MAX_KEYFRAMES_PER_PROPERTY) return spec;
    nextList = [...list, { t, value, easing }].sort((a, b) => a.t - b.t);
    if (!isStrictlyOrdered(nextList)) return spec;
  }

  const nextKeyframes = { ...existingMap, [property]: nextList };
  return replaceClipAt(spec, loc, { ...loc.clip, keyframes: nextKeyframes });
}

/**
 * Removes the keyframe at `t` (within `1e-3`s). Drops the property entry when it becomes empty.
 * Returns `spec` unchanged if the clip, property or keyframe does not exist.
 */
export function removeKeyframe(
  spec: VideoSpec,
  clipId: string,
  property: string,
  t: number,
): VideoSpec {
  const loc = findClipLocation(spec, clipId);
  if (!loc) return spec;
  const existingMap = loc.clip.keyframes;
  const list = existingMap?.[property];
  if (!existingMap || !list) return spec;

  const idx = findKeyframeIndex(list, t);
  if (idx === -1) return spec;

  const nextList = list.filter((_, i) => i !== idx);
  let nextKeyframes: Record<string, Keyframe[]>;
  if (nextList.length === 0) {
    const { [property]: _removed, ...rest } = existingMap;
    nextKeyframes = rest;
  } else {
    nextKeyframes = { ...existingMap, [property]: nextList };
  }

  return replaceClipAt(spec, loc, withKeyframes(loc.clip, nextKeyframes));
}

/**
 * Moves the keyframe at `fromT` (within `1e-3`s) to `toT`, keeping the list sorted.
 * Returns `spec` unchanged if missing, out of range or colliding with another keyframe.
 */
export function moveKeyframe(
  spec: VideoSpec,
  clipId: string,
  property: string,
  fromT: number,
  toT: number,
): VideoSpec {
  const loc = findClipLocation(spec, clipId);
  if (!loc) return spec;
  const existingMap = loc.clip.keyframes;
  const list = existingMap?.[property];
  if (!existingMap || !list) return spec;

  const idx = findKeyframeIndex(list, fromT);
  if (idx === -1) return spec;
  if (!isValidTime(toT, loc.clip.duration)) return spec;

  const nextList = list
    .map((kf, i) => (i === idx ? { ...kf, t: toT } : kf))
    .sort((a, b) => a.t - b.t);
  if (!isStrictlyOrdered(nextList)) return spec;

  return replaceClipAt(spec, loc, {
    ...loc.clip,
    keyframes: { ...existingMap, [property]: nextList },
  });
}

/**
 * Updates the easing curve of the keyframe at `t` (within `1e-3`s).
 * Returns `spec` unchanged if missing or easing id is unknown.
 */
export function setKeyframeEasing(
  spec: VideoSpec,
  clipId: string,
  property: string,
  t: number,
  easing: string,
): VideoSpec {
  const loc = findClipLocation(spec, clipId);
  if (!loc) return spec;
  if (!isEasingId(easing)) return spec;
  const existingMap = loc.clip.keyframes;
  const list = existingMap?.[property];
  if (!existingMap || !list) return spec;

  const idx = findKeyframeIndex(list, t);
  if (idx === -1) return spec;

  const nextList = list.map((kf, i) => (i === idx ? { ...kf, easing } : kf));
  return replaceClipAt(spec, loc, {
    ...loc.clip,
    keyframes: { ...existingMap, [property]: nextList },
  });
}
