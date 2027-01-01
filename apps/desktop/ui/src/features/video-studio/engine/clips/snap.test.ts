import { describe, expect, it } from 'vitest';
import { makeImageClip, makeSpec, makeTrack } from './fixtures';
import { snapClipStart, snapPoints, snapTime, thresholdSeconds } from './snap';

describe('snap', () => {
  it('collects sorted, deduplicated snap points ignoring hidden tracks and excepted clip', () => {
    const spec = makeSpec(
      [],
      [
        makeTrack('t1', [makeImageClip('a', 0, 2), makeImageClip('b', 2, 3)]),
        makeTrack('t2', [makeImageClip('hidden', 1, 9)], true),
      ],
    );
    expect(snapPoints(spec, 'b', 1.5)).toEqual([0, 1.5, 2]);
  });

  it('snaps time and clip start/end edges within threshold', () => {
    const points = [0, 2, 5];
    expect(snapTime(2.08, points, 0.1)).toEqual({ time: 2, target: 2 });
    expect(snapTime(2.2, points, 0.1)).toEqual({ time: 2.2, target: null });

    // End edge (3 + 1.95 = 4.95) is closer to 5 than start edge is to 2.
    expect(snapClipStart(3, 1.95, points, 0.1)).toEqual({ start: 3.05, target: 5 });
    // Start edge (1.98) is closer to 2 than end edge is to 5.
    expect(snapClipStart(1.98, 2.9, points, 0.1)).toEqual({ start: 2, target: 2 });
    expect(snapClipStart(10, 1, points, 0.1)).toEqual({ start: 10, target: null });
  });

  it('computes thresholdSeconds from pxPerSecond', () => {
    expect(thresholdSeconds(80, 8)).toBe(0.1);
    expect(thresholdSeconds(0, 8)).toBe(0);
  });
});
