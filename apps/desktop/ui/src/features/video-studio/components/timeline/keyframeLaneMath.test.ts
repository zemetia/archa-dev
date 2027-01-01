import type { Clip } from '@archa/bindings';
import { describe, expect, it } from 'vitest';
import {
  allClipKeyframeTimes,
  clipTimeFromPlayhead,
  keyframeTimeFromDrag,
  neighborBounds,
  segmentKeyframeAt,
} from './keyframeLaneMath';

function makeClip(overrides: Partial<Clip> = {}): Clip {
  return {
    id: 'c1',
    kind: 'image',
    name: 'img.png',
    start: 2,
    duration: 5,
    trimIn: 0,
    layout: { x: 0.5, y: 0.5, scale: 1, rotation: 0, opacity: 1 },
    ...overrides,
  };
}

describe('keyframeLaneMath', () => {
  it('clamps clipTimeFromPlayhead within [0, duration]', () => {
    const clip = makeClip({ start: 2, duration: 5 });
    expect(clipTimeFromPlayhead(0, clip)).toBe(0);
    expect(clipTimeFromPlayhead(4.5, clip)).toBe(2.5);
    expect(clipTimeFromPlayhead(10, clip)).toBe(5);
  });

  it('snaps drag time to frame and bounds by neighbors and clip duration', () => {
    // origin 1.0s, +100px at 100 px/s -> 2.0s snapped to 30fps
    expect(keyframeTimeFromDrag(0, 100, 1, 100, 30, 5, null, null)).toBeCloseTo(2, 4);
    // bounded by next neighbor at 1.5s
    const boundedHigh = keyframeTimeFromDrag(0, 200, 1, 100, 30, 5, 0.5, 1.5);
    expect(boundedHigh).toBeLessThan(1.5);
    // bounded by prev neighbor at 0.5s
    const boundedLow = keyframeTimeFromDrag(100, 0, 1, 100, 30, 5, 0.5, 1.5);
    expect(boundedLow).toBeGreaterThan(0.5);
    // bounded by 0..duration
    expect(keyframeTimeFromDrag(100, -500, 1, 100, 30, 5, null, null)).toBe(0);
    expect(keyframeTimeFromDrag(0, 1000, 1, 100, 30, 5, null, null)).toBe(5);
  });

  it('returns neighbor bounds for first, middle, and last keyframes', () => {
    const list = [
      { t: 0, value: 0, easing: 'linear' },
      { t: 1, value: 0.5, easing: 'easeInOut' },
      { t: 2, value: 1, easing: 'linear' },
    ];
    expect(neighborBounds(list, 0)).toEqual({ prevT: null, nextT: 1 });
    expect(neighborBounds(list, 1)).toEqual({ prevT: 0, nextT: 2 });
    expect(neighborBounds(list, 2)).toEqual({ prevT: 1, nextT: null });
  });

  it('deduplicates keyframe times across properties', () => {
    const clip = makeClip({
      keyframes: {
        x: [
          { t: 0, value: 0, easing: 'linear' },
          { t: 2, value: 1, easing: 'linear' },
        ],
        opacity: [
          { t: 0, value: 0, easing: 'linear' },
          { t: 1, value: 1, easing: 'linear' },
        ],
      },
    });
    expect(allClipKeyframeTimes(clip)).toEqual([0, 1, 2]);
  });

  it('finds outgoing segment keyframe', () => {
    const list = [
      { t: 0, value: 0, easing: 'linear' },
      { t: 2, value: 1, easing: 'easeIn' },
      { t: 4, value: 0, easing: 'easeOut' },
    ];
    expect(segmentKeyframeAt(list, 1)?.t).toBe(0);
    expect(segmentKeyframeAt(list, 3)?.t).toBe(2);
    expect(segmentKeyframeAt(list, 4.5)).toBeNull();
  });
});
