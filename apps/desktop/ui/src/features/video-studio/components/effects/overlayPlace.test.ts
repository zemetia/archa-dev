import type { Clip, VideoSpec } from '@archa/bindings';
import { describe, expect, it } from 'vitest';
import { placeOverlayClip } from './overlayPlace';

function clip(id: string, start: number, duration: number): Clip {
  return {
    id,
    kind: 'image',
    name: id,
    start,
    duration,
    trimIn: 0,
    layout: { x: 0.5, y: 0.5, scale: 1, rotation: 0, opacity: 1 },
  };
}

describe('placeOverlayClip', () => {
  it('reuses a free track above the target clip', () => {
    const target = clip('c1', 1, 3);
    const spec: VideoSpec = {
      version: 2,
      id: 'v1',
      name: 'Test',
      prompt: '',
      aspect: { width: 16, height: 9 },
      resolution: 1080,
      fps: 30,
      style: '3d',
      shots: [],
      tracks: [
        { id: 't1', name: 'Track 1', hidden: false, clips: [target] },
        { id: 't2', name: 'Track 2', hidden: false, clips: [clip('c2', 5, 2)] },
      ],
    };
    const res = placeOverlayClip(spec, target, { path: 'logo.png', kind: 'image' });
    expect(res.spec.tracks).toHaveLength(2);
    expect(res.spec.tracks[1]?.clips.find((c) => c.id === res.clipId)?.duration).toBe(3);
  });

  it('creates a new track above when existing tracks above overlap', () => {
    const target = clip('c1', 1, 3);
    const spec: VideoSpec = {
      version: 2,
      id: 'v1',
      name: 'Test',
      prompt: '',
      aspect: { width: 16, height: 9 },
      resolution: 1080,
      fps: 30,
      style: '3d',
      shots: [],
      tracks: [
        { id: 't1', name: 'Track 1', hidden: false, clips: [target] },
        { id: 't2', name: 'Track 2', hidden: false, clips: [clip('c2', 2, 2)] },
      ],
    };
    const res = placeOverlayClip(spec, target, { path: 'logo.svg', kind: 'svg' });
    expect(res.spec.tracks).toHaveLength(3);
    expect(res.spec.tracks[1]?.clips[0]?.id).toBe(res.clipId);
    expect(res.spec.tracks[1]?.clips[0]?.start).toBe(1);
    expect(res.spec.tracks[1]?.clips[0]?.duration).toBe(3);
  });
});
