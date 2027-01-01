import type { Clip, ClipEffect, Keyframe, VideoSpec } from '@archa/bindings';
import { MATCH_EPS, sanitizeAnimation, valueAt } from '../animation';
import { MIN_CLIP_SECONDS } from './constants';
import { newId, usedClipIds } from './ids';
import { clipEnd, findClip, isSourceBound } from './query';

function canSplitAt(clip: Clip, t: number): boolean {
  return t > clip.start + MIN_CLIP_SECONDS && t < clipEnd(clip) - MIN_CLIP_SECONDS;
}

function easingAt(kfs: readonly Keyframe[], t: number): string {
  let active = kfs[0]?.easing ?? 'linear';
  for (const kf of kfs) {
    if (kf.t <= t) active = kf.easing;
    else break;
  }
  return active;
}

function cloneEffect(fx: ClipEffect): ClipEffect {
  return { ...fx, params: { ...fx.params } };
}

function splitKeyframes(
  keyframes: Record<string, Keyframe[]> | undefined,
  cutOffset: number,
  leftAllowedEffects: Set<string> | null,
  rightAllowedEffects: Set<string> | null,
): { left?: Record<string, Keyframe[]>; right?: Record<string, Keyframe[]> } {
  if (!keyframes) return {};

  const left: Record<string, Keyframe[]> = {};
  const right: Record<string, Keyframe[]> = {};

  const isAllowed = (prop: string, allowed: Set<string> | null): boolean => {
    if (!prop.startsWith('fx.')) return true;
    if (!allowed) return false;
    const rest = prop.slice(3);
    const dot = rest.indexOf('.');
    return dot > 0 && allowed.has(rest.slice(0, dot));
  };

  for (const [prop, list] of Object.entries(keyframes)) {
    if (list.length === 0) continue;
    const first = list[0];
    if (!first) continue;
    const cutVal = valueAt(list, cutOffset, first.value);
    const cutEasing = easingAt(list, cutOffset);

    if (isAllowed(prop, leftAllowedEffects)) {
      const leftList = list.filter((k) => k.t <= cutOffset + MATCH_EPS).map((k) => ({ ...k }));
      if (!leftList.some((k) => Math.abs(k.t - cutOffset) <= MATCH_EPS)) {
        leftList.push({ t: cutOffset, value: cutVal, easing: cutEasing });
      }
      leftList.sort((a, b) => a.t - b.t);
      if (leftList.length > 0) left[prop] = leftList;
    }

    if (isAllowed(prop, rightAllowedEffects)) {
      const rightList = list
        .filter((k) => k.t >= cutOffset - MATCH_EPS)
        .map((k) => ({ ...k, t: Math.max(0, k.t - cutOffset) }));
      if (!rightList.some((k) => Math.abs(k.t) <= MATCH_EPS)) {
        rightList.unshift({ t: 0, value: cutVal, easing: cutEasing });
      }
      rightList.sort((a, b) => a.t - b.t);
      if (rightList.length > 0) right[prop] = rightList;
    }
  }

  return {
    ...(Object.keys(left).length > 0 ? { left } : {}),
    ...(Object.keys(right).length > 0 ? { right } : {}),
  };
}

export function splitClip(spec: VideoSpec, clipId: string, t: number): VideoSpec {
  const found = findClip(spec, clipId);
  if (!found || !canSplitAt(found.clip, t)) return spec;

  const { track, trackIndex, clip, clipIndex } = found;
  const end = clipEnd(clip);
  const cutOffset = t - clip.start;
  const rightId = newId(clip.id, usedClipIds(spec));

  const leftEffects = clip.effects?.filter((e) => e.kind !== 'fadeOut').map(cloneEffect);
  const rightEffects = clip.effects?.filter((e) => e.kind !== 'fadeIn').map(cloneEffect);
  const leftFxIds = leftEffects ? new Set(leftEffects.map((e) => e.id)) : null;
  const rightFxIds = rightEffects ? new Set(rightEffects.map((e) => e.id)) : null;

  const { left: leftKfs, right: rightKfs } = splitKeyframes(
    clip.keyframes,
    cutOffset,
    leftFxIds,
    rightFxIds,
  );

  const { keyframes: _k, effects: _e, ...baseClip } = clip;

  const left: Clip = {
    ...baseClip,
    duration: cutOffset,
    layout: { ...clip.layout },
    ...(clip.text ? { text: { ...clip.text } } : {}),
    ...(leftKfs ? { keyframes: leftKfs } : {}),
    ...(leftEffects && leftEffects.length > 0 ? { effects: leftEffects } : {}),
  };

  const right: Clip = {
    ...baseClip,
    id: rightId,
    start: t,
    duration: end - t,
    trimIn: isSourceBound(clip.kind) ? clip.trimIn + cutOffset : 0,
    layout: { ...clip.layout },
    ...(clip.text ? { text: { ...clip.text } } : {}),
    ...(rightKfs ? { keyframes: rightKfs } : {}),
    ...(rightEffects && rightEffects.length > 0 ? { effects: rightEffects } : {}),
  };

  const clips = [
    ...track.clips.slice(0, clipIndex),
    left,
    right,
    ...track.clips.slice(clipIndex + 1),
  ];
  const tracks = spec.tracks.map((tr, i) => (i === trackIndex ? { ...tr, clips } : tr));

  // Keep transitions attached to the adjacent half:
  // outgoing edge (`from === clip.id`) moves to `right`, incoming edge (`to === clip.id`) stays on `left`.
  const transitions = spec.transitions?.map((tr) => {
    if (tr.from === clip.id) return { ...tr, from: rightId };
    if (tr.to === clip.id) return { ...tr, to: left.id };
    return tr;
  });

  const next: VideoSpec = {
    ...spec,
    tracks,
    ...(transitions !== undefined ? { transitions } : {}),
  };
  return sanitizeAnimation(next);
}

export function splitAt(spec: VideoSpec, t: number, selectedClipId: string | null): VideoSpec {
  if (selectedClipId !== null) {
    const found = findClip(spec, selectedClipId);
    if (found && canSplitAt(found.clip, t)) {
      return splitClip(spec, selectedClipId, t);
    }
  }

  const targets: string[] = [];
  for (const track of spec.tracks) {
    if (track.hidden) continue;
    for (const clip of track.clips) {
      if (canSplitAt(clip, t)) {
        targets.push(clip.id);
      }
    }
  }
  if (targets.length === 0) return spec;

  let current = spec;
  for (const id of targets) {
    current = splitClip(current, id, t);
  }
  return current;
}
