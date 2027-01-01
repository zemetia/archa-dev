import type { Clip, ClipKind, Shot, Track, VideoSpec } from '@archa/bindings';
import { EPS } from './constants';

export function isSourceBound(kind: ClipKind): boolean {
  return kind === 'scene' || kind === 'video' || kind === 'audio';
}

export interface FoundClip {
  track: Track;
  trackIndex: number;
  clip: Clip;
  clipIndex: number;
}

export interface Layer {
  clip: Clip;
  trackIndex: number;
  localT: number;
}

export interface SceneAt {
  layer: Layer;
  shot: Shot;
}

export function clipEnd(clip: Clip): number {
  return clip.start + clip.duration;
}

export function compositionDuration(spec: VideoSpec): number {
  if (spec.tracks.length === 0) {
    return spec.shots.reduce((sum, shot) => sum + shot.duration, 0);
  }
  let maxEnd = 0;
  for (const track of spec.tracks) {
    if (track.hidden) continue;
    for (const clip of track.clips) {
      const end = clipEnd(clip);
      if (end > maxEnd) maxEnd = end;
    }
  }
  return maxEnd;
}

export function totalFrames(spec: VideoSpec): number {
  return Math.max(1, Math.round(compositionDuration(spec) * spec.fps));
}

export function findClip(spec: VideoSpec, clipId: string): FoundClip | null {
  for (let trackIndex = 0; trackIndex < spec.tracks.length; trackIndex += 1) {
    const track = spec.tracks[trackIndex];
    if (!track) continue;
    const clipIndex = track.clips.findIndex((c) => c.id === clipId);
    const clip = clipIndex !== -1 ? track.clips[clipIndex] : undefined;
    if (clip) {
      return { track, trackIndex, clip, clipIndex };
    }
  }
  return null;
}

export function sourceLength(spec: VideoSpec, clip: Clip): number | null {
  if (clip.kind === 'scene') {
    const shot = spec.shots.find((s) => s.id === clip.shotId);
    return shot ? shot.duration : null;
  }
  if (clip.kind === 'video' || clip.kind === 'audio') {
    return clip.sourceDuration ?? null;
  }
  return null;
}

export function activeLayers(spec: VideoSpec, t: number): Layer[] {
  const total = compositionDuration(spec);
  if (total <= 0) return [];
  const atEnd = t >= total - EPS;
  const layers: Layer[] = [];
  for (let trackIndex = 0; trackIndex < spec.tracks.length; trackIndex += 1) {
    const track = spec.tracks[trackIndex];
    if (!track || track.hidden) continue;
    for (const clip of track.clips) {
      const end = clipEnd(clip);
      const isActive = (t >= clip.start - EPS && t < end - EPS) || (atEnd && end >= total - EPS);
      if (!isActive) continue;
      const raw = clip.trimIn + (t - clip.start);
      const localT = Math.min(clip.trimIn + clip.duration, Math.max(clip.trimIn, raw));
      layers.push({ clip, trackIndex, localT });
    }
  }
  return layers;
}

export function sceneAt(spec: VideoSpec, t: number): SceneAt | null {
  for (const layer of activeLayers(spec, t)) {
    if (layer.clip.kind !== 'scene' || !layer.clip.shotId) continue;
    const shot = spec.shots.find((s) => s.id === layer.clip.shotId);
    if (shot) {
      return { layer, shot };
    }
  }
  return null;
}

export function overlayLayers(spec: VideoSpec, t: number): Layer[] {
  return activeLayers(spec, t).filter(
    (layer) => layer.clip.kind !== 'scene' && layer.clip.kind !== 'audio',
  );
}
