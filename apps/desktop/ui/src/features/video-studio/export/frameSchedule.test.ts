import type { VideoSpec } from '@archa/bindings';
import { describe, expect, it } from 'vitest';
import { scheduleFrame } from './frameSchedule';

const camera = { preset: 'orbit', speed: 1, distance: 1, easing: 'linear', extra: {} };
const shot = (id: string, duration: number) => ({
  id,
  title: id,
  description: '',
  duration,
  camera,
  params: [],
  assets: [],
});
const spec: VideoSpec = {
  id: 'v',
  name: 'v',
  prompt: '',
  aspect: { width: 16, height: 9 },
  fps: 30,
  resolution: 1080,
  style: '3d',
  version: 2,
  tracks: [],
  shots: [shot('a', 2), shot('b', 1)],
};

describe('scheduleFrame', () => {
  it('starts at the first shot', () => {
    expect(scheduleFrame(spec, 0)).toEqual({ shotIndex: 0, localT: 0 });
  });

  it('is n / fps inside a shot', () => {
    expect(scheduleFrame(spec, 15)).toEqual({ shotIndex: 0, localT: 0.5 });
  });

  it('enters the next shot exactly at the boundary', () => {
    expect(scheduleFrame(spec, 60)).toEqual({ shotIndex: 1, localT: 0 });
  });

  it('keeps the last frame inside the last shot', () => {
    expect(scheduleFrame(spec, 89).shotIndex).toBe(1);
  });
});
