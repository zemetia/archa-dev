import type { Clip, VideoSpec } from '@archa/bindings';
import {
  addClip,
  clipEnd,
  clipFromAsset,
  EPS,
  findClip,
  newId,
  usedClipIds,
  usedTrackIds,
} from '../engineBridge';

export interface OverlayAsset {
  readonly path: string;
  readonly kind: 'image' | 'svg';
  readonly name?: string;
}

function hasOverlap(track: { clips: readonly Clip[] }, start: number, duration: number): boolean {
  const end = start + duration;
  return track.clips.some((c) => end > c.start + EPS && start < clipEnd(c) - EPS);
}

/**
 * Places an image/svg overlay clip spanning the same time range as `targetClip`
 * on the first available track above `targetClip`, creating a new track above it if needed.
 */
export function placeOverlayClip(
  spec: VideoSpec,
  targetClip: Clip,
  asset: OverlayAsset,
): { spec: VideoSpec; clipId: string | null } {
  const loc = findClip(spec, targetClip.id);
  if (!loc) return { spec, clipId: null };

  const base = clipFromAsset(asset, targetClip.start, usedClipIds(spec));
  if (!base) return { spec, clipId: null };

  const overlay: Clip = { ...base, start: targetClip.start, duration: targetClip.duration };

  for (let i = loc.trackIndex + 1; i < spec.tracks.length; i += 1) {
    const track = spec.tracks[i];
    if (track && !hasOverlap(track, overlay.start, overlay.duration)) {
      return {
        spec: addClip(spec, overlay, track.id, overlay.start),
        clipId: overlay.id,
      };
    }
  }

  // No free track above: insert a new track directly above `targetClip`'s track.
  const newTrackId = newId('t', usedTrackIds(spec));
  const insertAt = loc.trackIndex + 1;
  const tracks = [
    ...spec.tracks.slice(0, insertAt),
    { id: newTrackId, name: `Track ${spec.tracks.length + 1}`, hidden: false, clips: [] },
    ...spec.tracks.slice(insertAt),
  ];
  const withTrack: VideoSpec = { ...spec, tracks };
  return {
    spec: addClip(withTrack, overlay, newTrackId, overlay.start),
    clipId: overlay.id,
  };
}
