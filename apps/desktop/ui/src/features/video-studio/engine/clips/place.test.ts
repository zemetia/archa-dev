import { describe, expect, it } from 'vitest';
import { makeImageClip, makeTrack } from './fixtures';
import { resolveStart } from './place';

describe('resolveStart', () => {
  it('returns desired when free and clamps negative desired to 0', () => {
    const track = makeTrack('t1', [makeImageClip('a', 2, 2)]);
    expect(resolveStart(track, 1, 5)).toBe(5);
    expect(resolveStart(track, 1, -2)).toBe(0);
  });

  it('picks the nearest non-overlapping slot when colliding', () => {
    const track = makeTrack('t1', [makeImageClip('a', 2, 2), makeImageClip('b', 6, 2)]);
    // Desired 2.5 collides with [2,4]; placing before at 0 is dist 2.5, after at 4 is dist 1.5.
    expect(resolveStart(track, 2, 2.5)).toBe(4);
    // Desired 1.5 with duration 2 collides with [2,4]; 0 is dist 1.5, 4 is dist 2.5.
    expect(resolveStart(track, 2, 1.5)).toBe(0);
  });

  it('ignores the specified clip id', () => {
    const track = makeTrack('t1', [makeImageClip('a', 2, 2)]);
    expect(resolveStart(track, 2, 2.5, 'a')).toBe(2.5);
  });

  it('returns null for invalid inputs', () => {
    const track = makeTrack('t1', []);
    expect(resolveStart(track, 0, 1)).toBeNull();
    expect(resolveStart(track, -1, 1)).toBeNull();
    expect(resolveStart(track, Number.NaN, 1)).toBeNull();
  });
});
