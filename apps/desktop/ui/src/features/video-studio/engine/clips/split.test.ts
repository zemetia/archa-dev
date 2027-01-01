import { describe, expect, it } from 'vitest';
import { makeImageClip, makeSceneClip, makeShot, makeSpec, makeTrack } from './fixtures';
import { splitAt, splitClip } from './split';

describe('split', () => {
  it('splits a scene clip and advances trimIn on the right half', () => {
    const spec = makeSpec(
      [makeShot('a', 5)],
      [makeTrack('t1', [makeSceneClip('c-a', 'a', 1, 4, 0.5)])],
    );
    const next = splitClip(spec, 'c-a', 2.5);
    const clips = next.tracks[0]?.clips ?? [];
    expect(clips).toHaveLength(2);
    expect(clips[0]).toMatchObject({ id: 'c-a', start: 1, duration: 1.5, trimIn: 0.5 });
    expect(clips[1]).toMatchObject({ id: 'c-a-1', start: 2.5, duration: 2.5, trimIn: 2 });
  });

  it('keeps trimIn at 0 for image clips', () => {
    const spec = makeSpec([], [makeTrack('t1', [makeImageClip('c-i', 0, 4)])]);
    const next = splitClip(spec, 'c-i', 1.5);
    expect(next.tracks[0]?.clips[1]).toMatchObject({ start: 1.5, duration: 2.5, trimIn: 0 });
  });

  it('returns the same spec when splitting at or too close to edges', () => {
    const spec = makeSpec([], [makeTrack('t1', [makeImageClip('c-i', 1, 2)])]);
    expect(splitClip(spec, 'c-i', 1)).toBe(spec);
    expect(splitClip(spec, 'c-i', 1.1)).toBe(spec);
    expect(splitClip(spec, 'c-i', 2.9)).toBe(spec);
    expect(splitClip(spec, 'c-i', 3)).toBe(spec);
  });

  it('splits only selected clip in splitAt, or all non-hidden clips when none selected', () => {
    const spec = makeSpec(
      [makeShot('a', 4)],
      [
        makeTrack('t1', [makeSceneClip('c-a', 'a', 0, 4)]),
        makeTrack('t2', [makeImageClip('c-i', 0, 4)]),
        makeTrack('t3', [makeImageClip('c-h', 0, 4)], true),
      ],
    );
    const one = splitAt(spec, 2, 'c-i');
    expect(one.tracks[0]?.clips).toHaveLength(1);
    expect(one.tracks[1]?.clips).toHaveLength(2);
    expect(one.tracks[2]?.clips).toHaveLength(1);

    const all = splitAt(spec, 2, null);
    expect(all.tracks[0]?.clips).toHaveLength(2);
    expect(all.tracks[1]?.clips).toHaveLength(2);
    expect(all.tracks[2]?.clips).toHaveLength(1);
  });
});
