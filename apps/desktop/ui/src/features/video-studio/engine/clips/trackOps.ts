import type { Track, VideoSpec } from '@archa/bindings';
import { sanitizeAnimation } from '../animation';
import { newId, usedTrackIds } from './ids';

export function addTrack(spec: VideoSpec, name?: string): VideoSpec {
  const id = newId('t', usedTrackIds(spec));
  const track: Track = {
    id,
    name: name ?? `Track ${spec.tracks.length + 1}`,
    hidden: false,
    clips: [],
  };
  return { ...spec, tracks: [...spec.tracks, track] };
}

export function removeTrack(spec: VideoSpec, trackId: string): VideoSpec {
  const index = spec.tracks.findIndex((t) => t.id === trackId);
  const removed = index !== -1 ? spec.tracks[index] : undefined;
  if (!removed) return spec;
  const tracks = spec.tracks.filter((t) => t.id !== trackId);

  const removedShotIds = new Set<string>();
  for (const clip of removed.clips) {
    if (clip.kind === 'scene' && clip.shotId) {
      removedShotIds.add(clip.shotId);
    }
  }
  if (removedShotIds.size === 0) {
    return sanitizeAnimation({ ...spec, tracks });
  }

  const stillUsed = new Set<string>();
  for (const track of tracks) {
    for (const clip of track.clips) {
      if (clip.kind === 'scene' && clip.shotId) {
        stillUsed.add(clip.shotId);
      }
    }
  }
  const shots = spec.shots.filter((s) => !removedShotIds.has(s.id) || stillUsed.has(s.id));
  return sanitizeAnimation({
    ...spec,
    tracks,
    shots: shots.length === spec.shots.length ? spec.shots : shots,
  });
}

export function setTrackHidden(spec: VideoSpec, trackId: string, hidden: boolean): VideoSpec {
  const index = spec.tracks.findIndex((t) => t.id === trackId);
  const track = index !== -1 ? spec.tracks[index] : undefined;
  if (!track || track.hidden === hidden) return spec;
  const tracks = spec.tracks.map((t, i) => (i === index ? { ...t, hidden } : t));
  return { ...spec, tracks };
}

export function renameTrack(spec: VideoSpec, trackId: string, name: string): VideoSpec {
  const index = spec.tracks.findIndex((t) => t.id === trackId);
  const track = index !== -1 ? spec.tracks[index] : undefined;
  if (!track || track.name === name) return spec;
  const tracks = spec.tracks.map((t, i) => (i === index ? { ...t, name } : t));
  return { ...spec, tracks };
}
