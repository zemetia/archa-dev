import { describe, expect, it } from 'vitest';
import { makeSceneClip, makeShot, makeSpec, makeTrack } from './fixtures';
import { retimeShot } from './retime';

describe('retimeShot', () => {
  it('follows the source and ripples later clips (matches Rust upgrade.rs test)', () => {
    const spec = makeSpec(
      [makeShot('a', 2), makeShot('b', 3)],
      [makeTrack('t1', [makeSceneClip('c-a', 'a', 0, 2), makeSceneClip('c-b', 'b', 2, 3)])],
    );
    const next = retimeShot(spec, 'a', 4);
    expect(next.shots[0]?.duration).toBe(4);
    expect(next.tracks[0]?.clips.map((c) => [c.id, c.start, c.duration])).toEqual([
      ['c-a', 0, 4],
      ['c-b', 4, 3],
    ]);
  });

  it('leaves a trimmed clip alone when shot grows (matches Rust upgrade.rs test)', () => {
    const spec = makeSpec([makeShot('a', 4)], [makeTrack('t1', [makeSceneClip('c-a', 'a', 0, 1)])]);
    const next = retimeShot(spec, 'a', 6);
    expect(next.shots[0]?.duration).toBe(6);
    expect(next.tracks[0]?.clips.map((c) => [c.id, c.start, c.duration])).toEqual([['c-a', 0, 1]]);
  });

  it('clamps a trimmed clip when shot shrinks below clip end', () => {
    const spec = makeSpec(
      [makeShot('a', 4)],
      [makeTrack('t1', [makeSceneClip('c-a', 'a', 0, 2, 1)])],
    );
    const next = retimeShot(spec, 'a', 2);
    expect(next.tracks[0]?.clips[0]).toMatchObject({ trimIn: 1, duration: 1 });
  });

  it('returns the same spec when unchanged or missing', () => {
    const spec = makeSpec([makeShot('a', 2)], [makeTrack('t1', [makeSceneClip('c-a', 'a', 0, 2)])]);
    expect(retimeShot(spec, 'a', 2)).toBe(spec);
    expect(retimeShot(spec, 'missing', 4)).toBe(spec);
  });
});
