import type { Clip, Keyframe, ParamValue, VideoSpec } from '@archa/bindings';
import { setEffectParam } from './editEffects';
import { addKeyframe, removeKeyframe } from './editKeyframes';
import { MAX_VOLUME, parsePropertyKey } from './keys';
import {
  findClipLocation,
  isHexColor,
  MATCH_EPS,
  replaceClipAt,
  TIME_EPS,
  withKeyframes,
} from './validate';

export type KeyframeState = 'none' | 'animated' | 'on-key';

/**
 * Reports whether a property has no keyframes (`'none'`), has keyframes but none at `tc`
 * (`'animated'`), or has a keyframe within `1e-3`s of `tc` (`'on-key'`).
 */
export function keyframeState(clip: Clip, property: string, tc: number): KeyframeState {
  const list = clip.keyframes?.[property];
  if (!list || list.length === 0) return 'none';
  return list.some((kf) => Math.abs(kf.t - tc) <= MATCH_EPS) ? 'on-key' : 'animated';
}

/**
 * Toggles a keyframe at `tc`: removes it if already on a keyframe, otherwise adds it
 * with `currentValue` and `easing`.
 */
export function toggleKeyframe(
  spec: VideoSpec,
  clipId: string,
  property: string,
  tc: number,
  currentValue: ParamValue,
  easing: string,
): VideoSpec {
  const loc = findClipLocation(spec, clipId);
  if (!loc) return spec;
  if (keyframeState(loc.clip, property, tc) === 'on-key') {
    return removeKeyframe(spec, clipId, property, tc);
  }
  return addKeyframe(spec, clipId, property, tc, currentValue, easing);
}

/**
 * After Effects style value edit:
 * - If the property already has keyframes, adds/replaces a keyframe at `tc`.
 * - Otherwise writes the static value (`layout`, `text.color`, or effect param).
 * - Static `param.*` values belong to the shot, so editing them when not animated is a no-op.
 */
export function editValue(
  spec: VideoSpec,
  clipId: string,
  property: string,
  tc: number,
  value: ParamValue,
  easing = 'easeInOut',
): VideoSpec {
  const loc = findClipLocation(spec, clipId);
  if (!loc) return spec;

  const list = loc.clip.keyframes?.[property];
  if (list && list.length > 0) {
    return addKeyframe(spec, clipId, property, tc, value, easing);
  }

  const parsed = parsePropertyKey(property);
  if (!parsed) return spec;

  if (parsed.kind === 'layout') {
    if (typeof value !== 'number' || !Number.isFinite(value)) return spec;
    if (parsed.key === 'opacity' && (value < 0 || value > 1)) return spec;
    if (parsed.key === 'scale' && value <= 0) return spec;
    return replaceClipAt(spec, loc, {
      ...loc.clip,
      layout: { ...loc.clip.layout, [parsed.key]: value },
    });
  }

  if (parsed.kind === 'volume') {
    if (typeof value !== 'number' || !Number.isFinite(value) || value < 0 || value > MAX_VOLUME) {
      return spec;
    }
    if (loc.clip.kind !== 'audio' && loc.clip.kind !== 'video') return spec;
    return replaceClipAt(spec, loc, { ...loc.clip, volume: value });
  }

  if (parsed.kind === 'color') {
    if (!loc.clip.text || typeof value !== 'string' || !isHexColor(value)) return spec;
    return replaceClipAt(spec, loc, {
      ...loc.clip,
      text: { ...loc.clip.text, color: value },
    });
  }

  if (parsed.kind === 'fx') {
    if (typeof value !== 'number') return spec;
    return setEffectParam(spec, clipId, parsed.effectId, parsed.param, value);
  }

  // `param.*` static values belong to the shot, not the clip.
  return spec;
}

/**
 * Finds the nearest keyframe time strictly before (`'prev'`) or after (`'next'`) `tc`
 * (using `1e-3`s tolerance). When `property` is `null`, searches all properties on the clip.
 */
export function neighborKeyframeTime(
  clip: Clip,
  property: string | null,
  tc: number,
  dir: 'prev' | 'next',
): number | null {
  const keyframes = clip.keyframes;
  if (!keyframes) return null;

  const lists = property === null ? Object.values(keyframes) : [keyframes[property] ?? []];
  let best: number | null = null;

  for (const list of lists) {
    for (const kf of list) {
      if (dir === 'prev' && kf.t < tc - MATCH_EPS) {
        if (best === null || kf.t > best) best = kf.t;
      } else if (dir === 'next' && kf.t > tc + MATCH_EPS) {
        if (best === null || kf.t < best) best = kf.t;
      }
    }
  }

  return best;
}

/**
 * Drops keyframes outside `[0, clip.duration]` (clamping `duration < t <= duration + 1e-6`).
 * Returns the same `clip` reference when nothing changes.
 */
export function clampKeyframesToClip(clip: Clip): Clip {
  const keyframes = clip.keyframes;
  if (!keyframes) return clip;

  const duration = clip.duration;
  const nextMap: Record<string, Keyframe[]> = {};
  let changed = false;

  for (const [prop, list] of Object.entries(keyframes)) {
    const nextList: Keyframe[] = [];
    let listChanged = false;
    for (const kf of list) {
      if (!Number.isFinite(kf.t) || kf.t < 0 || kf.t > duration + TIME_EPS) {
        listChanged = true;
        continue;
      }
      if (kf.t > duration) {
        nextList.push({ ...kf, t: duration });
        listChanged = true;
      } else {
        nextList.push(kf);
      }
    }
    if (nextList.length === 0) {
      changed = true;
      continue;
    }
    if (listChanged) {
      changed = true;
      nextMap[prop] = nextList;
    } else {
      nextMap[prop] = list;
    }
  }

  return changed ? withKeyframes(clip, nextMap) : clip;
}
