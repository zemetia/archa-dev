import type { Clip, ClipEffect, Keyframe, VideoSpec } from '@archa/bindings';
import { sanitizeAnimation } from '../animation';
import { EPS } from './constants';
import { newId, usedClipIds, usedTrackIds } from './ids';
import { resolveStart } from './place';
import { clipEnd, findClip } from './query';

function sortClips(clips: Clip[]): Clip[] {
  return [...clips].sort((a, b) => a.start - b.start);
}

function cloneKeyframes(
  keyframes: Record<string, Keyframe[]> | undefined,
): Record<string, Keyframe[]> | undefined {
  if (!keyframes) return undefined;
  const out: Record<string, Keyframe[]> = {};
  for (const [k, list] of Object.entries(keyframes)) {
    out[k] = list.map((kf) => ({ ...kf }));
  }
  return out;
}

function cloneEffects(effects: ClipEffect[] | undefined): ClipEffect[] | undefined {
  if (!effects) return undefined;
  return effects.map((fx) => ({ ...fx, params: { ...fx.params } }));
}

export function moveClip(
  spec: VideoSpec,
  clipId: string,
  newStart: number,
  targetTrackId?: string,
): VideoSpec {
  const found = findClip(spec, clipId);
  if (!found) return spec;

  const destIndex =
    targetTrackId === undefined
      ? found.trackIndex
      : spec.tracks.findIndex((t) => t.id === targetTrackId);
  if (destIndex === -1) return spec;

  const destTrack = spec.tracks[destIndex];
  if (!destTrack) return spec;
  const resolved = resolveStart(destTrack, found.clip.duration, newStart, found.clip.id);
  if (resolved === null) return spec;
  if (destIndex === found.trackIndex && Math.abs(resolved - found.clip.start) < EPS) {
    return spec;
  }

  const moved: Clip = { ...found.clip, start: resolved };
  const tracks = spec.tracks.map((tr, i) => {
    if (i === found.trackIndex && i === destIndex) {
      return { ...tr, clips: sortClips(tr.clips.map((c) => (c.id === clipId ? moved : c))) };
    }
    if (i === found.trackIndex) {
      return { ...tr, clips: tr.clips.filter((c) => c.id !== clipId) };
    }
    if (i === destIndex) {
      return { ...tr, clips: sortClips([...tr.clips, moved]) };
    }
    return tr;
  });
  return sanitizeAnimation({ ...spec, tracks });
}

export function duplicateClip(spec: VideoSpec, clipId: string): VideoSpec {
  const found = findClip(spec, clipId);
  if (!found) return spec;

  const resolved = resolveStart(found.track, found.clip.duration, clipEnd(found.clip));
  if (resolved === null) return spec;

  const clonedKfs = cloneKeyframes(found.clip.keyframes);
  const clonedFx = cloneEffects(found.clip.effects);
  const { keyframes: _k, effects: _e, ...base } = found.clip;
  const copy: Clip = {
    ...base,
    id: newId(found.clip.id, usedClipIds(spec)),
    start: resolved,
    layout: { ...found.clip.layout },
    ...(found.clip.text ? { text: { ...found.clip.text } } : {}),
    ...(clonedKfs ? { keyframes: clonedKfs } : {}),
    ...(clonedFx ? { effects: clonedFx } : {}),
  };
  const tracks = spec.tracks.map((tr, i) =>
    i === found.trackIndex ? { ...tr, clips: sortClips([...tr.clips, copy]) } : tr,
  );
  return { ...spec, tracks };
}

export function removeClip(spec: VideoSpec, clipId: string, ripple = false): VideoSpec {
  const found = findClip(spec, clipId);
  if (!found) return spec;

  const removed = found.clip;
  const removedEnd = clipEnd(removed);
  const tracks = spec.tracks.map((tr, i) => {
    if (i !== found.trackIndex) return tr;
    const nextClips = tr.clips
      .filter((c) => c.id !== clipId)
      .map((c) =>
        ripple && c.start >= removedEnd - EPS
          ? { ...c, start: Math.max(0, c.start - removed.duration) }
          : c,
      );
    return { ...tr, clips: nextClips };
  });

  if (removed.kind === 'scene' && removed.shotId) {
    const stillUsed = tracks.some((tr) =>
      tr.clips.some((c) => c.kind === 'scene' && c.shotId === removed.shotId),
    );
    if (!stillUsed) {
      const shots = spec.shots.filter((s) => s.id !== removed.shotId);
      return sanitizeAnimation({ ...spec, tracks, shots });
    }
  }
  return sanitizeAnimation({ ...spec, tracks });
}

export function addClip(
  spec: VideoSpec,
  clip: Clip,
  trackId: string | null,
  desiredStart: number,
): VideoSpec {
  let tracks = spec.tracks;
  let targetIndex: number;
  if (trackId === null) {
    const id = newId('t', usedTrackIds(spec));
    targetIndex = tracks.length;
    tracks = [...tracks, { id, name: `Track ${tracks.length + 1}`, hidden: false, clips: [] }];
  } else {
    targetIndex = tracks.findIndex((t) => t.id === trackId);
    if (targetIndex === -1) return spec;
  }

  const destTrack = tracks[targetIndex];
  if (!destTrack) return spec;
  const resolved = resolveStart(destTrack, clip.duration, desiredStart);
  if (resolved === null) return spec;

  const used = usedClipIds(spec);
  const id = clip.id && !used.has(clip.id) ? clip.id : newId(clip.id || 'c', used);
  const placed: Clip = {
    ...clip,
    id,
    start: resolved,
    layout: { ...clip.layout },
    ...(clip.text ? { text: { ...clip.text } } : {}),
  };
  const nextTracks = tracks.map((tr, i) =>
    i === targetIndex ? { ...tr, clips: sortClips([...tr.clips, placed]) } : tr,
  );
  return { ...spec, tracks: nextTracks };
}

export function updateClip(
  spec: VideoSpec,
  clipId: string,
  patch: Partial<Pick<Clip, 'name' | 'layout' | 'text' | 'muted'>>,
): VideoSpec {
  const found = findClip(spec, clipId);
  if (!found) return spec;

  const { track, trackIndex, clip, clipIndex } = found;
  const updated: Clip = {
    ...clip,
    ...(patch.name !== undefined ? { name: patch.name } : {}),
    ...(patch.muted !== undefined ? { muted: patch.muted } : {}),
    ...(patch.layout !== undefined ? { layout: { ...clip.layout, ...patch.layout } } : {}),
    ...(patch.text !== undefined
      ? { text: clip.text ? { ...clip.text, ...patch.text } : { ...patch.text } }
      : {}),
  };
  const clips = track.clips.map((c, i) => (i === clipIndex ? updated : c));
  const tracks = spec.tracks.map((tr, i) => (i === trackIndex ? { ...tr, clips } : tr));
  return { ...spec, tracks };
}
