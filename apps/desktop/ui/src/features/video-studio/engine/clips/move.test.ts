import { describe, expect, it } from 'vitest';
import {
  makeImageClip,
  makeSampleTextClip,
  makeSceneClip,
  makeShot,
  makeSpec,
  makeTrack,
} from './fixtures';
import { addClip, duplicateClip, moveClip, removeClip, updateClip } from './move';

describe('move and clip ops', () => {
  it('moves freely, resolves overlaps, and moves across tracks', () => {
    const spec = makeSpec(
      [],
      [
        makeTrack('t1', [makeImageClip('a', 0, 2), makeImageClip('b', 4, 2)]),
        makeTrack('t2', [makeImageClip('c', 1, 2)]),
      ],
    );
    expect(moveClip(spec, 'a', 0)).toBe(spec);
    expect(moveClip(spec, 'a', 2).tracks[0]?.clips[0]).toMatchObject({ id: 'a', start: 2 });
    // Onto 'b' [4, 6] -> nearest free slot is 2 (dist 2.5 vs 6 dist 1.5 -> 6).
    expect(moveClip(spec, 'a', 4.5).tracks[0]?.clips.find((c) => c.id === 'a')?.start).toBe(6);

    const cross = moveClip(spec, 'a', 0, 't2');
    expect(cross.tracks[0]?.clips.map((c) => c.id)).toEqual(['b']);
    expect(cross.tracks[1]?.clips.find((c) => c.id === 'a')?.start).toBe(3);
    expect(moveClip(spec, 'a', 0, 'missing')).toBe(spec);
  });

  it('duplicates a clip right after original and shares shotId for scene clips', () => {
    const spec = makeSpec([makeShot('a', 4)], [makeTrack('t1', [makeSceneClip('c-a', 'a', 0, 2)])]);
    const dup = duplicateClip(spec, 'c-a');
    expect(dup.tracks[0]?.clips).toHaveLength(2);
    expect(dup.tracks[0]?.clips[1]).toMatchObject({
      id: 'c-a-1',
      start: 2,
      duration: 2,
      shotId: 'a',
    });
  });

  it('removes with optional ripple and prunes unused shot', () => {
    const spec = makeSpec(
      [makeShot('a', 2), makeShot('b', 3)],
      [makeTrack('t1', [makeSceneClip('c-a', 'a', 0, 2), makeSceneClip('c-b', 'b', 2, 3)])],
    );
    const noRipple = removeClip(spec, 'c-a', false);
    expect(noRipple.tracks[0]?.clips[0]).toMatchObject({ id: 'c-b', start: 2 });
    expect(noRipple.shots.map((s) => s.id)).toEqual(['b']);

    const rippled = removeClip(spec, 'c-a', true);
    expect(rippled.tracks[0]?.clips[0]).toMatchObject({ id: 'c-b', start: 0 });
    expect(rippled.shots.map((s) => s.id)).toEqual(['b']);
  });

  it('adds clip on a new track when trackId is null and ensures unique id', () => {
    const spec = makeSpec([], [makeTrack('t1', [makeImageClip('c-i', 0, 2)])]);
    const added = addClip(spec, makeImageClip('c-i', 0, 1), null, 1);
    expect(added.tracks).toHaveLength(2);
    expect(added.tracks[1]?.clips[0]).toMatchObject({ id: 'c-i-1', start: 1 });
  });

  it('merges shallow name, layout, and text updates', () => {
    const textClip = makeSampleTextClip('c-t', 0, 3, 'Hello');
    const spec = makeSpec([], [makeTrack('t1', [textClip])]);
    const updated = updateClip(spec, 'c-t', {
      name: 'Intro',
      layout: { ...textClip.layout, opacity: 0.5 },
      text: { content: 'Hello', size: 0.08, color: '#ff0000', weight: 700 },
    });
    expect(updated.tracks[0]?.clips[0]).toMatchObject({
      name: 'Intro',
      layout: { x: 0.5, y: 0.5, scale: 1, rotation: 0, opacity: 0.5 },
      text: { content: 'Hello', size: 0.08, color: '#ff0000', weight: 700 },
    });
  });
});
