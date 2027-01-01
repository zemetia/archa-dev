import type { Clip, Keyframe, VideoSpec } from '@archa/bindings';
import { MATCH_EPS, sanitizeAnimation, valueAt } from '../animation';
import { EPS, MIN_CLIP_SECONDS } from './constants';
import { clipEnd, findClip, isSourceBound, sourceLength } from './query';

function easingAt(kfs: readonly Keyframe[], t: number): string {
  let active = kfs[0]?.easing ?? 'linear';
  for (const kf of kfs) {
    if (kf.t <= t) active = kf.easing;
    else break;
  }
  return active;
}

function shiftKeyframesForStartTrim(
  keyframes: Record<string, Keyframe[]> | undefined,
  delta: number,
  nextDuration: number,
): Record<string, Keyframe[]> | undefined {
  if (!keyframes || Math.abs(delta) < EPS) return keyframes;
  const out: Record<string, Keyframe[]> = {};
  for (const [prop, list] of Object.entries(keyframes)) {
    if (list.length === 0) continue;
    const first = list[0];
    if (!first) continue;
    const hasBeforeZero = delta > 0 && list.some((k) => k.t < delta - MATCH_EPS);
    const shifted = list
      .map((k) => ({ ...k, t: k.t - delta }))
      .filter((k) => k.t >= -MATCH_EPS && k.t <= nextDuration + MATCH_EPS)
      .map((k) => ({ ...k, t: Math.max(0, Math.min(nextDuration, k.t)) }));

    if (hasBeforeZero && !shifted.some((k) => Math.abs(k.t) <= MATCH_EPS)) {
      const boundaryVal = valueAt(list, delta, first.value);
      shifted.unshift({ t: 0, value: boundaryVal, easing: easingAt(list, delta) });
    }
    shifted.sort((a, b) => a.t - b.t);
    if (shifted.length > 0) out[prop] = shifted;
  }
  return Object.keys(out).length > 0 ? out : undefined;
}

function clampKeyframesForEndTrim(
  keyframes: Record<string, Keyframe[]> | undefined,
  nextDuration: number,
): Record<string, Keyframe[]> | undefined {
  if (!keyframes) return undefined;
  const out: Record<string, Keyframe[]> = {};
  for (const [prop, list] of Object.entries(keyframes)) {
    if (list.length === 0) continue;
    const first = list[0];
    if (!first) continue;
    const hasAfterEnd = list.some((k) => k.t > nextDuration + MATCH_EPS);
    const kept = list
      .filter((k) => k.t <= nextDuration + MATCH_EPS)
      .map((k) => ({ ...k, t: Math.min(nextDuration, k.t) }));

    if (hasAfterEnd && !kept.some((k) => Math.abs(k.t - nextDuration) <= MATCH_EPS)) {
      const boundaryVal = valueAt(list, nextDuration, first.value);
      kept.push({ t: nextDuration, value: boundaryVal, easing: easingAt(list, nextDuration) });
    }
    kept.sort((a, b) => a.t - b.t);
    if (kept.length > 0) out[prop] = kept;
  }
  return Object.keys(out).length > 0 ? out : undefined;
}

export function trimClipStart(spec: VideoSpec, clipId: string, newStart: number): VideoSpec {
  const found = findClip(spec, clipId);
  if (!found || !Number.isFinite(newStart)) return spec;

  const { track, trackIndex, clip, clipIndex } = found;
  const end = clipEnd(clip);

  let prevEnd = 0;
  for (const other of track.clips) {
    if (other.id === clip.id) continue;
    const otherEnd = clipEnd(other);
    if (other.start < clip.start && otherEnd > prevEnd) {
      prevEnd = otherEnd;
    }
  }

  let minStart = Math.max(0, prevEnd);
  const srcLen = sourceLength(spec, clip);
  if (srcLen !== null) {
    minStart = Math.max(minStart, clip.start - clip.trimIn);
  }
  const maxStart = end - MIN_CLIP_SECONDS;
  const clamped = Math.min(maxStart, Math.max(minStart, newStart));
  if (Math.abs(clamped - clip.start) < EPS) return spec;

  const delta = clamped - clip.start;
  const nextDuration = end - clamped;
  const nextTrimIn = isSourceBound(clip.kind) ? Math.max(0, clip.trimIn + delta) : 0;
  const nextKfs = shiftKeyframesForStartTrim(clip.keyframes, delta, nextDuration);
  const { keyframes: _k, ...baseClip } = clip;
  const updated: Clip = {
    ...baseClip,
    start: clamped,
    duration: nextDuration,
    trimIn: nextTrimIn,
    ...(nextKfs ? { keyframes: nextKfs } : {}),
  };
  const clips = track.clips.map((c, i) => (i === clipIndex ? updated : c));
  const tracks = spec.tracks.map((tr, i) => (i === trackIndex ? { ...tr, clips } : tr));
  return sanitizeAnimation({ ...spec, tracks });
}

export function trimClipEnd(spec: VideoSpec, clipId: string, newEnd: number): VideoSpec {
  const found = findClip(spec, clipId);
  if (!found || !Number.isFinite(newEnd)) return spec;

  const { track, trackIndex, clip, clipIndex } = found;
  const end = clipEnd(clip);

  let nextStart = Number.POSITIVE_INFINITY;
  for (const other of track.clips) {
    if (other.id === clip.id) continue;
    if (other.start >= end - EPS && other.start < nextStart) {
      nextStart = other.start;
    }
  }

  const minEnd = clip.start + MIN_CLIP_SECONDS;
  let maxEnd = nextStart;
  const srcLen = sourceLength(spec, clip);
  if (srcLen !== null) {
    maxEnd = Math.min(maxEnd, clip.start + (srcLen - clip.trimIn));
  }
  const clamped = Math.min(maxEnd, Math.max(minEnd, newEnd));
  if (Math.abs(clamped - end) < EPS) return spec;

  const nextDuration = clamped - clip.start;
  const nextKfs = clampKeyframesForEndTrim(clip.keyframes, nextDuration);
  const { keyframes: _k, ...baseClip } = clip;
  const updated: Clip = {
    ...baseClip,
    duration: nextDuration,
    ...(nextKfs ? { keyframes: nextKfs } : {}),
  };
  const clips = track.clips.map((c, i) => (i === clipIndex ? updated : c));
  const tracks = spec.tracks.map((tr, i) => (i === trackIndex ? { ...tr, clips } : tr));
  return sanitizeAnimation({ ...spec, tracks });
}
