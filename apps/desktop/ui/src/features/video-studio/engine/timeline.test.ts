import { describe, expect, it } from 'vitest';
import { buildSlots, frameCount, frameTime, locate, totalDuration } from './timeline';
import type { Shot, VideoSpec } from './types';

function makeShot(id: string, duration: number): Shot {
  return {
    id,
    title: id,
    description: '',
    duration,
    camera: { preset: 'dolly-in', speed: 1, distance: 1, easing: 'linear', extra: {} },
    params: [],
    assets: [],
  };
}

function makeSpec(shots: Shot[], fps: number): VideoSpec {
  return {
    id: 'v1',
    name: 'Test',
    prompt: '',
    aspect: { width: 16, height: 9 },
    resolution: 1080,
    fps,
    style: '3d',
    version: 2,
    tracks: [],
    shots,
  };
}

describe('timeline', () => {
  it('builds cumulative slots and totals duration', () => {
    const shots = [makeShot('a', 2), makeShot('b', 3), makeShot('c', 1.5)];
    const slots = buildSlots(shots);
    expect(slots.map((s) => ({ index: s.index, id: s.shot.id, start: s.start }))).toEqual([
      { index: 0, id: 'a', start: 0 },
      { index: 1, id: 'b', start: 2 },
      { index: 2, id: 'c', start: 5 },
    ]);
    expect(totalDuration(shots)).toBe(6.5);
  });

  it('locates boundaries, clamping, and single-shot videos', () => {
    const shots = [makeShot('a', 2), makeShot('b', 3)];
    expect(locate(shots, -1)).toEqual({ index: 0, localT: 0 });
    expect(locate(shots, 0)).toEqual({ index: 0, localT: 0 });
    expect(locate(shots, 1.25)).toEqual({ index: 0, localT: 1.25 });
    expect(locate(shots, 2)).toEqual({ index: 1, localT: 0 });
    expect(locate(shots, 4)).toEqual({ index: 1, localT: 2 });
    expect(locate(shots, 5)).toEqual({ index: 1, localT: 3 });
    expect(locate(shots, 99)).toEqual({ index: 1, localT: 3 });

    const single = [makeShot('only', 4)];
    expect(locate(single, 0)).toEqual({ index: 0, localT: 0 });
    expect(locate(single, 2)).toEqual({ index: 0, localT: 2 });
    expect(locate(single, 4)).toEqual({ index: 0, localT: 4 });
  });

  it('computes frameCount and frameTime', () => {
    const spec = makeSpec([makeShot('a', 5)], 30);
    expect(frameCount(spec)).toBe(150);
    expect(frameTime(0, 30)).toBe(0);
    expect(frameTime(30, 30)).toBe(1);
    expect(frameTime(15, 30)).toBe(0.5);
    expect(frameCount(makeSpec([], 30))).toBe(1);
  });
});
