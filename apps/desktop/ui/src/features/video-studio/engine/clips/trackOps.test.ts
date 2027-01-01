import { describe, expect, it } from 'vitest';
import { makeImageClip, makeSceneClip, makeShot, makeSpec, makeTrack } from './fixtures';
import { addTrack, removeTrack, renameTrack, setTrackHidden } from './trackOps';

describe('trackOps', () => {
  it('adds tracks with generated ids and default names', () => {
    const spec = makeSpec([], []);
    const next = addTrack(spec);
    expect(next.tracks).toHaveLength(1);
    expect(next.tracks[0]).toEqual({ id: 't-1', name: 'Track 1', hidden: false, clips: [] });
    const named = addTrack(next, 'Overlay');
    expect(named.tracks[1]?.name).toBe('Overlay');
  });

  it('removes a track and prunes unused scene shots only', () => {
    const spec = makeSpec(
      [makeShot('a', 2), makeShot('b', 3)],
      [
        makeTrack('t1', [makeSceneClip('c-a', 'a', 0, 2), makeSceneClip('c-b', 'b', 2, 3)]),
        makeTrack('t2', [makeSceneClip('c-b2', 'b', 0, 3)]),
      ],
    );
    const next = removeTrack(spec, 't1');
    expect(next.tracks.map((t) => t.id)).toEqual(['t2']);
    expect(next.shots.map((s) => s.id)).toEqual(['b']);
    expect(removeTrack(spec, 'missing')).toBe(spec);
  });

  it('toggles visibility and renames, keeping reference on no-op', () => {
    const spec = makeSpec([], [makeTrack('t1', [makeImageClip('c-1', 0, 1)])]);
    expect(setTrackHidden(spec, 't1', false)).toBe(spec);
    const hidden = setTrackHidden(spec, 't1', true);
    expect(hidden.tracks[0]?.hidden).toBe(true);

    expect(renameTrack(spec, 't1', 't1')).toBe(spec);
    expect(renameTrack(spec, 't1', 'Main').tracks[0]?.name).toBe('Main');
  });
});
