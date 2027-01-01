import type { Clip, ClipLayout, Shot, Track, VideoSpec } from '@archa/bindings';

export const DEFAULT_TEST_LAYOUT: ClipLayout = {
  x: 0.5,
  y: 0.5,
  scale: 1,
  rotation: 0,
  opacity: 1,
};

export function makeShot(id: string, duration: number, title = id.toUpperCase()): Shot {
  return {
    id,
    title,
    description: '',
    duration,
    camera: {
      preset: 'orbit',
      speed: 1,
      distance: 1,
      easing: 'linear',
      extra: {},
    },
    params: [],
    assets: [],
  };
}

export function makeSceneClip(
  id: string,
  shotId: string,
  start: number,
  duration: number,
  trimIn = 0,
): Clip {
  return {
    id,
    kind: 'scene',
    name: shotId.toUpperCase(),
    start,
    duration,
    trimIn,
    shotId,
    layout: { ...DEFAULT_TEST_LAYOUT },
  };
}

export function makeImageClip(
  id: string,
  start: number,
  duration: number,
  assetPath = 'images/a.png',
): Clip {
  return {
    id,
    kind: 'image',
    name: 'a.png',
    start,
    duration,
    trimIn: 0,
    assetPath,
    layout: { ...DEFAULT_TEST_LAYOUT },
  };
}

export function makeVideoClip(
  id: string,
  start: number,
  duration: number,
  sourceDuration: number,
  trimIn = 0,
  assetPath = 'videos/v.mp4',
): Clip {
  return {
    id,
    kind: 'video',
    name: 'v.mp4',
    start,
    duration,
    trimIn,
    sourceDuration,
    assetPath,
    layout: { ...DEFAULT_TEST_LAYOUT },
  };
}

export function makeAudioClip(
  id: string,
  start: number,
  duration: number,
  sourceDuration: number,
  trimIn = 0,
  assetPath = 'audio/a.mp3',
): Clip {
  return {
    id,
    kind: 'audio',
    name: 'a.mp3',
    start,
    duration,
    trimIn,
    sourceDuration,
    assetPath,
    layout: { ...DEFAULT_TEST_LAYOUT },
  };
}

export function makeSampleTextClip(
  id: string,
  start: number,
  duration: number,
  content = 'Title',
): Clip {
  return {
    id,
    kind: 'text',
    name: content,
    start,
    duration,
    trimIn: 0,
    text: {
      content,
      size: 0.08,
      color: '#ffffff',
      weight: 700,
    },
    layout: { ...DEFAULT_TEST_LAYOUT },
  };
}

export function makeTrack(id: string, clips: Clip[], hidden = false, name = id): Track {
  return { id, name, hidden, clips };
}

export function makeSpec(shots: Shot[], tracks: Track[], fps = 30): VideoSpec {
  return {
    id: 'v1',
    name: 'Test',
    prompt: '',
    aspect: { width: 16, height: 9 },
    resolution: 1080,
    fps,
    style: '3d',
    shots,
    version: 2,
    tracks,
  };
}
