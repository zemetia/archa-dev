import { describe, expect, it } from 'vitest';
import { makeImageClip, makeSceneClip, makeShot, makeSpec, makeTrack } from './fixtures';
import { trimClipEnd, trimClipStart } from './trim';

describe('trim', () => {
  it('clamps trimClipStart by 0, neighbour, source bound, and MIN_CLIP_SECONDS', () => {
    const spec = makeSpec(
      [makeShot('a', 5)],
      [makeTrack('t1', [makeSceneClip('c-a', 'a', 2, 2, 1)])],
    );
    // Source bound: cannot go earlier than start - trimIn = 1.
    const revealed = trimClipStart(spec, 'c-a', 0);
    expect(revealed.tracks[0]?.clips[0]).toMatchObject({ start: 1, duration: 3, trimIn: 0 });

    // MIN_CLIP_SECONDS: cannot go past end - 0.1 = 3.9.
    const shortest = trimClipStart(spec, 'c-a', 10);
    expect(shortest.tracks[0]?.clips[0]?.start).toBeCloseTo(3.9);
    expect(shortest.tracks[0]?.clips[0]?.duration).toBeCloseTo(0.1);
    expect(shortest.tracks[0]?.clips[0]?.trimIn).toBeCloseTo(2.9);

    // Neighbour clamp.
    const withPrev = makeSpec(
      [makeShot('a', 5)],
      [makeTrack('t1', [makeImageClip('prev', 0, 1.5), makeSceneClip('c-a', 'a', 2, 2, 1)])],
    );
    expect(trimClipStart(withPrev, 'c-a', 0).tracks[0]?.clips[1]?.start).toBe(1.5);
  });

  it('keeps trimIn at 0 for image clips when trimming start', () => {
    const spec = makeSpec([], [makeTrack('t1', [makeImageClip('c-i', 1, 3)])]);
    const next = trimClipStart(spec, 'c-i', 2);
    expect(next.tracks[0]?.clips[0]).toMatchObject({ start: 2, duration: 2, trimIn: 0 });
  });

  it('clamps trimClipEnd by MIN_CLIP_SECONDS, neighbour, and source bound', () => {
    const spec = makeSpec(
      [makeShot('a', 4)],
      [makeTrack('t1', [makeSceneClip('c-a', 'a', 1, 2, 1)])],
    );
    // Source bound: start + (4 - 1) = 4.
    expect(trimClipEnd(spec, 'c-a', 10).tracks[0]?.clips[0]?.duration).toBe(3);
    // MIN_CLIP_SECONDS: start + 0.1 = 1.1.
    expect(trimClipEnd(spec, 'c-a', 0).tracks[0]?.clips[0]?.duration).toBeCloseTo(0.1);

    // Neighbour clamp.
    const withNext = makeSpec(
      [makeShot('a', 10)],
      [makeTrack('t1', [makeSceneClip('c-a', 'a', 1, 2, 0), makeImageClip('next', 4, 1)])],
    );
    expect(trimClipEnd(withNext, 'c-a', 8).tracks[0]?.clips[0]?.duration).toBe(3);
  });
});
