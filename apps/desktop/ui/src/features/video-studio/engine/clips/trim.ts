import type { Clip, VideoSpec } from '@archa/bindings';
import { EPS, MIN_CLIP_SECONDS } from './constants';
import { clipEnd, findClip, isSourceBound, sourceLength } from './query';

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

  const nextTrimIn = isSourceBound(clip.kind)
    ? Math.max(0, clip.trimIn + (clamped - clip.start))
    : 0;
  const updated: Clip = {
    ...clip,
    start: clamped,
    duration: end - clamped,
    trimIn: nextTrimIn,
  };
  const clips = track.clips.map((c, i) => (i === clipIndex ? updated : c));
  const tracks = spec.tracks.map((tr, i) => (i === trackIndex ? { ...tr, clips } : tr));
  return { ...spec, tracks };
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

  const updated: Clip = { ...clip, duration: clamped - clip.start };
  const clips = track.clips.map((c, i) => (i === clipIndex ? updated : c));
  const tracks = spec.tracks.map((tr, i) => (i === trackIndex ? { ...tr, clips } : tr));
  return { ...spec, tracks };
}
