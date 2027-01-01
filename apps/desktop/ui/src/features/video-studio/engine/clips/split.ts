import type { Clip, VideoSpec } from '@archa/bindings';
import { MIN_CLIP_SECONDS } from './constants';
import { newId, usedClipIds } from './ids';
import { clipEnd, findClip, isSourceBound } from './query';

function canSplitAt(clip: Clip, t: number): boolean {
  return t > clip.start + MIN_CLIP_SECONDS && t < clipEnd(clip) - MIN_CLIP_SECONDS;
}

export function splitClip(spec: VideoSpec, clipId: string, t: number): VideoSpec {
  const found = findClip(spec, clipId);
  if (!found || !canSplitAt(found.clip, t)) return spec;

  const { track, trackIndex, clip, clipIndex } = found;
  const end = clipEnd(clip);
  const left: Clip = { ...clip, duration: t - clip.start };
  const right: Clip = {
    ...clip,
    id: newId(clip.id, usedClipIds(spec)),
    start: t,
    duration: end - t,
    trimIn: isSourceBound(clip.kind) ? clip.trimIn + (t - clip.start) : 0,
    layout: { ...clip.layout },
    ...(clip.text ? { text: { ...clip.text } } : {}),
  };

  const clips = [
    ...track.clips.slice(0, clipIndex),
    left,
    right,
    ...track.clips.slice(clipIndex + 1),
  ];
  const tracks = spec.tracks.map((tr, i) => (i === trackIndex ? { ...tr, clips } : tr));
  return { ...spec, tracks };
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
