import type { Clip, VideoSpec } from '@archa/bindings';
import { describe, expect, it } from 'vitest';
import {
  findAdjacentNextClip,
  findTransitionForEdge,
  listTrackTransitions,
  maxTransitionDuration,
} from './transitionOptions';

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

function makeSpec(clips: Clip[]): VideoSpec {
  return {
    version: 2,
    id: 'v1',
    name: 'Test',
    prompt: '',
    aspect: { width: 16, height: 9 },
    resolution: 1080,
    fps: 30,
    style: '3d',
    shots: [],
    tracks: [{ id: 't1', name: 'Track 1', hidden: false, clips }],
    transitions: [
      { id: 'tr-1', from: 'c1', to: 'c2', kind: 'crossfade', duration: 0.8, easing: 'easeInOut' },
    ],
  };
}

describe('transitionOptions', () => {
  it('detects adjacent clips within 0.02s and ignores gapped clips', () => {
    const spec = makeSpec([clip('c1', 0, 2), clip('c2', 2.01, 2), clip('c3', 5, 1)]);
    expect(findAdjacentNextClip(spec, 'c1')?.to.id).toBe('c2');
    expect(findAdjacentNextClip(spec, 'c2')).toBeNull();
    expect(findAdjacentNextClip(spec, 'c3')).toBeNull();
  });

  it('caps max transition duration at min(catalog max, both clip durations)', () => {
    expect(maxTransitionDuration(clip('a', 0, 1.2), clip('b', 1.2, 5))).toBe(1.2);
    expect(maxTransitionDuration(clip('a', 0, 10), clip('b', 10, 10))).toBe(3);
  });

  it('finds transition for edge and lists track markers', () => {
    const spec = makeSpec([clip('c1', 0, 2), clip('c2', 2, 2)]);
    expect(findTransitionForEdge(spec, 'c1', 'c2')?.id).toBe('tr-1');
    const track = spec.tracks[0];
    expect(track).toBeDefined();
    if (!track) return;
    const markers = listTrackTransitions(spec, track);
    expect(markers).toHaveLength(1);
    expect(markers[0]?.cut).toBe(2);
  });
});
