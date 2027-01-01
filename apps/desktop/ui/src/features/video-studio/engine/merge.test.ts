import type { Clip, VideoProject } from '@archa/bindings';
import { describe, expect, it } from 'vitest';
import { deepEqual, mergeProjects } from './merge';

function clip(id: string, start: number, duration = 2): Clip {
  return {
    id,
    kind: 'image',
    name: id,
    start,
    duration,
    trimIn: 0,
    assetPath: `images/${id}.png`,
    layout: { x: 0.5, y: 0.5, scale: 1, rotation: 0, opacity: 1 },
  };
}

function project(): VideoProject {
  return {
    spec: {
      id: 'p1',
      name: 'Demo',
      prompt: '',
      aspect: { width: 9, height: 16 },
      fps: 30,
      resolution: 1080,
      style: '3d',
      version: 3,
      shots: [],
      tracks: [
        { id: 't1', name: 'Photos', hidden: false, clips: [clip('a', 0), clip('b', 2)] },
        { id: 't2', name: 'Titles', hidden: false, clips: [] },
      ],
    },
    scenes: {},
  };
}

const clone = structuredClone<VideoProject>;

function clipsOf(p: VideoProject, track = 0): Clip[] {
  return p.spec.tracks[track]?.clips ?? [];
}

describe('mergeProjects', () => {
  it('keeps the studio edit and the agent edit when they touch different values', () => {
    const base = project();
    const local = clone(base);
    local.spec.fps = 24; // studio
    const theirs = clone(base);
    theirs.spec.name = 'Named by the agent';

    const { project: merged, clashes } = mergeProjects(base, local, theirs);

    expect(merged.spec.fps).toBe(24);
    expect(merged.spec.name).toBe('Named by the agent');
    expect(clashes).toBe(0);
  });

  it('merges clips by id: a studio move and an agent clip on the same track both stay', () => {
    const base = project();
    const local = clone(base);
    const a = clipsOf(local)[0];
    if (a) a.duration = 1.5; // studio trims clip a
    const theirs = clone(base);
    clipsOf(theirs).push(clip('c', 6)); // agent adds clip c

    const { project: merged, clashes } = mergeProjects(base, local, theirs);

    expect(clipsOf(merged).map((c) => c.id)).toEqual(['a', 'b', 'c']);
    expect(clipsOf(merged)[0]?.duration).toBe(1.5);
    expect(clashes).toBe(0);
  });

  it('keeps a clip only the studio added, after the clip it followed', () => {
    const base = project();
    const local = clone(base);
    clipsOf(local).splice(1, 0, clip('new', 4));
    const theirs = clone(base);
    theirs.spec.name = 'Agent';

    const { project: merged } = mergeProjects(base, local, theirs);

    expect(clipsOf(merged).map((c) => c.id)).toEqual(['a', 'new', 'b']);
    expect(merged.spec.name).toBe('Agent');
  });

  it('applies deletions from either side', () => {
    const base = project();
    const local = clone(base);
    local.spec.tracks[0]?.clips.splice(0, 1); // studio deletes a
    const theirs = clone(base);
    theirs.spec.tracks.splice(1, 1); // agent deletes track t2

    const { project: merged, clashes } = mergeProjects(base, local, theirs);

    expect(clipsOf(merged).map((c) => c.id)).toEqual(['b']);
    expect(merged.spec.tracks.map((t) => t.id)).toEqual(['t1']);
    expect(clashes).toBe(0);
  });

  it('lets the agent win a real clash and counts it', () => {
    const base = project();
    const local = clone(base);
    local.spec.name = 'Studio name';
    const theirs = clone(base);
    theirs.spec.name = 'Agent name';

    const { project: merged, clashes } = mergeProjects(base, local, theirs);

    expect(merged.spec.name).toBe('Agent name');
    expect(clashes).toBe(1);
  });

  it('keeps an agent edit to a clip the studio deleted, and counts the clash', () => {
    const base = project();
    const local = clone(base);
    local.spec.tracks[0]?.clips.splice(0, 1); // studio deletes a
    const theirs = clone(base);
    const a = clipsOf(theirs)[0];
    if (a) a.start = 0.5; // agent moves a

    const { project: merged, clashes } = mergeProjects(base, local, theirs);

    expect(clipsOf(merged).map((c) => c.id)).toEqual(['a', 'b']);
    expect(clipsOf(merged)[0]?.start).toBe(0.5);
    expect(clashes).toBe(1);
  });

  it('treats keyframe lists (no ids) as one value', () => {
    const base = project();
    const local = clone(base);
    const theirs = clone(base);
    const la = clipsOf(local)[0];
    const ta = clipsOf(theirs)[0];
    if (!la || !ta) throw new Error('no clip');
    la.keyframes = { opacity: [{ t: 0, value: 0, easing: 'linear' }] };
    ta.keyframes = { opacity: [{ t: 1, value: 1, easing: 'linear' }] };

    const { project: merged, clashes } = mergeProjects(base, local, theirs);

    expect(clipsOf(merged)[0]?.keyframes).toEqual(ta.keyframes);
    expect(clashes).toBe(1);
  });

  it('returns the studio copy unchanged when the agent wrote the same thing', () => {
    const base = project();
    const local = clone(base);
    local.spec.fps = 60;
    const { project: merged, clashes } = mergeProjects(base, local, clone(local));
    expect(deepEqual(merged, local)).toBe(true);
    expect(clashes).toBe(0);
  });
});

describe('deepEqual', () => {
  it('ignores keys set to undefined', () => {
    expect(deepEqual({ a: 1, b: undefined }, { a: 1 })).toBe(true);
    expect(deepEqual([1, { x: [2] }], [1, { x: [2] }])).toBe(true);
    expect(deepEqual({ a: 1 }, { a: 2 })).toBe(false);
  });
});
