import type { Clip, EffectKind, ParamValue, VideoSpec } from '@archa/bindings';
import fixturesData from '@video-data/animate-fixtures.json';
import { describe, expect, it } from 'vitest';
import { addEffect, addKeyframe, removeKeyframe } from './edit';

interface FixtureCase {
  name: string;
  clip: Clip;
  op: 'add_keyframe' | 'remove_keyframe' | 'add_effect';
  args: Record<string, unknown>;
  expected?: Clip;
  expectedError?: string;
}

function wrapSpec(clip: Clip): VideoSpec {
  return {
    id: 'v-fix',
    name: 'Fixture',
    prompt: '',
    aspect: { width: 16, height: 9 },
    resolution: 1080,
    fps: 30,
    style: '3d',
    shots: [],
    version: 3,
    tracks: [{ id: 't1', name: 'Main', hidden: false, clips: [clip] }],
  };
}

function runOp(spec: VideoSpec, clipId: string, f: FixtureCase): VideoSpec {
  if (f.op === 'add_keyframe') {
    return addKeyframe(
      spec,
      clipId,
      String(f.args.property),
      Number(f.args.t),
      f.args.value as ParamValue,
      String(f.args.easing),
    );
  }
  if (f.op === 'remove_keyframe') {
    return removeKeyframe(spec, clipId, String(f.args.property), Number(f.args.t));
  }
  return addEffect(spec, clipId, f.args.kind as EffectKind).spec;
}

const fixtures = fixturesData as unknown as FixtureCase[];

describe('animate-fixtures parity', () => {
  it('contains fixture cases', () => {
    expect(fixtures.length).toBeGreaterThan(0);
  });

  for (const fixture of fixtures) {
    it(fixture.name, () => {
      const spec = wrapSpec(fixture.clip);
      const next = runOp(spec, fixture.clip.id, fixture);

      if (fixture.expectedError !== undefined) {
        expect(next).toBe(spec);
        return;
      }

      const resultClip = next.tracks[0]?.clips[0];
      expect(resultClip).toEqual(fixture.expected);
    });
  }
});
