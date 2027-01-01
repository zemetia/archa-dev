import { describe, expect, it } from 'vitest';
import {
  makeAudioClip,
  makeImageClip,
  makeSampleTextClip,
  makeSceneClip,
  makeShot,
  makeSpec,
  makeTrack,
  makeVideoClip,
} from './fixtures';
import {
  activeLayers,
  clipEnd,
  compositionDuration,
  findClip,
  overlayLayers,
  sceneAt,
  sourceLength,
  totalFrames,
} from './query';

describe('query', () => {
  it('computes clipEnd and compositionDuration from non-hidden tracks or shots', () => {
    const shots = [makeShot('a', 2), makeShot('b', 3)];
    const empty = makeSpec(shots, []);
    expect(compositionDuration(empty)).toBe(5);
    expect(totalFrames(empty)).toBe(150);

    const sceneClip = makeSceneClip('c-a', 'a', 0, 2);
    const spec = makeSpec(shots, [
      makeTrack('t1', [sceneClip]),
      makeTrack('t2', [makeImageClip('c-i', 1, 6)], true),
    ]);
    expect(clipEnd(sceneClip)).toBe(2);
    expect(compositionDuration(spec)).toBe(2);

    const zero = makeSpec([], []);
    expect(compositionDuration(zero)).toBe(0);
    expect(totalFrames(zero)).toBe(1);
  });

  it('finds clips and source lengths by kind', () => {
    const scene = makeSceneClip('c-a', 'a', 0, 2);
    const vid = makeVideoClip('c-v', 0, 2, 10);
    const aud = makeAudioClip('c-au', 0, 2, 8);
    const img = makeImageClip('c-i', 0, 2);
    const txt = makeSampleTextClip('c-t', 0, 2);
    const spec = makeSpec(
      [makeShot('a', 4)],
      [makeTrack('t1', [scene]), makeTrack('t2', [vid, aud, img, txt])],
    );

    expect(findClip(spec, 'c-i')).toMatchObject({ trackIndex: 1, clipIndex: 2, clip: img });
    expect(findClip(spec, 'missing')).toBeNull();

    expect(sourceLength(spec, scene)).toBe(4);
    expect(sourceLength(spec, vid)).toBe(10);
    expect(sourceLength(spec, aud)).toBe(8);
    expect(sourceLength(spec, img)).toBeNull();
    expect(sourceLength(spec, txt)).toBeNull();
  });

  it('handles activeLayers boundaries and end-frame retention', () => {
    const spec = makeSpec(
      [makeShot('a', 2), makeShot('b', 3)],
      [
        makeTrack('t1', [makeSceneClip('c-a', 'a', 0, 2), makeSceneClip('c-b', 'b', 2, 3, 1)]),
        makeTrack('t2', [makeImageClip('c-i', 2, 3)]),
        makeTrack('t3', [makeAudioClip('c-au', 0, 5, 5)]),
      ],
    );

    expect(activeLayers(spec, 0).map((l) => l.clip.id)).toEqual(['c-a', 'c-au']);
    expect(activeLayers(spec, 2).map((l) => l.clip.id)).toEqual(['c-b', 'c-i', 'c-au']);
    // At very end (t = 5), clips reaching 5 stay active.
    const endLayers = activeLayers(spec, 5);
    expect(endLayers.map((l) => l.clip.id)).toEqual(['c-b', 'c-i', 'c-au']);
    expect(endLayers[0]?.localT).toBe(4); // trimIn 1 + duration 3

    // Overlays exclude scene and audio.
    expect(overlayLayers(spec, 2).map((l) => l.clip.id)).toEqual(['c-i']);
  });

  it('returns the lowest-track active scene in sceneAt', () => {
    const spec = makeSpec(
      [makeShot('a', 4), makeShot('b', 4)],
      [
        makeTrack('t1', [makeSceneClip('c-a', 'a', 0, 4)]),
        makeTrack('t2', [makeSceneClip('c-b', 'b', 0, 4)]),
      ],
    );
    expect(sceneAt(spec, 1)?.shot.id).toBe('a');
    expect(sceneAt(spec, 1)?.layer.trackIndex).toBe(0);

    const baseTrack = makeTrack('t1', [makeSceneClip('c-a', 'a', 0, 4)], true);
    const topTrack = makeTrack('t2', [makeSceneClip('c-b', 'b', 0, 4)]);
    const hiddenBase = makeSpec(spec.shots, [baseTrack, topTrack]);
    expect(sceneAt(hiddenBase, 1)?.shot.id).toBe('b');
    expect(sceneAt(hiddenBase, 10)?.shot.id).toBe('b');
  });
});
