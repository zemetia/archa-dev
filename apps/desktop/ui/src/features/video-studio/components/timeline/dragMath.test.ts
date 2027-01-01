import type { VideoSpec } from '@archa/bindings';
import { describe, expect, it } from 'vitest';
import { applyDragCommit, type DragState, resolveDrag, trackIdAtOffset } from './dragMath';

function makeSpec(): VideoSpec {
  return {
    version: 2,
    id: 'v1',
    name: 'Test',
    prompt: '',
    aspect: { width: 16, height: 9 },
    fps: 30,
    resolution: 1080,
    style: '3d',
    shots: [],
    tracks: [
      {
        id: 't1',
        name: 'Back',
        hidden: false,
        clips: [
          {
            id: 'c1',
            kind: 'image',
            name: 'One',
            start: 0,
            duration: 2,
            trimIn: 0,
            layout: { x: 0.5, y: 0.5, scale: 1, rotation: 0, opacity: 1 },
          },
          {
            id: 'c2',
            kind: 'image',
            name: 'Two',
            start: 5,
            duration: 2,
            trimIn: 0,
            layout: { x: 0.5, y: 0.5, scale: 1, rotation: 0, opacity: 1 },
          },
        ],
      },
      {
        id: 't2',
        name: 'Top',
        hidden: false,
        clips: [],
      },
    ],
  };
}

describe('dragMath', () => {
  it('resolves trackIdAtOffset in display order', () => {
    const display = [{ id: 't2' }, { id: 't1' }];
    expect(trackIdAtOffset(10, display, 36)).toBe('t2');
    expect(trackIdAtOffset(40, display, 36)).toBe('t1');
    expect(trackIdAtOffset(-1, display, 36)).toBeNull();
    expect(trackIdAtOffset(100, display, 36)).toBeNull();
  });

  it('snaps move drag to playhead and disables snap with Alt', () => {
    const spec = makeSpec();
    const drag: DragState = {
      clipId: 'c1',
      mode: 'move',
      originStart: 0,
      originDuration: 2,
      originTrackId: 't1',
      originClientX: 100,
      originClientY: 50,
    };

    // Move right by 296px at 100 px/s -> 2.96s, snaps to playhead 3.0s
    const snapped = resolveDrag(spec, drag, 396, 50, 100, 3.0, true, false);
    expect(snapped.draftStart).toBeCloseTo(3.0, 5);
    expect(snapped.snapTarget).toBeCloseTo(3.0, 5);

    const unsnapped = resolveDrag(spec, drag, 396, 50, 100, 3.0, true, true);
    expect(unsnapped.draftStart).toBeCloseTo(2.96, 5);
    expect(unsnapped.snapTarget).toBeNull();
  });

  it('moves clip vertically to another track and commits', () => {
    const spec = makeSpec();
    const drag: DragState = {
      clipId: 'c1',
      mode: 'move',
      originStart: 0,
      originDuration: 2,
      originTrackId: 't1',
      originClientX: 100,
      originClientY: 50,
    };
    // Moving up 36px from row 1 (t1) lands on row 0 (t2)
    const res = resolveDrag(spec, drag, 200, 14, 100, 0, false, false);
    expect(res.draftTrackId).toBe('t2');
    expect(res.draftStart).toBeCloseTo(1, 5);

    const next = applyDragCommit(spec, res);
    expect(next.tracks[0]?.clips.map((c) => c.id)).toEqual(['c2']);
    expect(next.tracks[1]?.clips.map((c) => c.id)).toEqual(['c1']);
    expect(next.tracks[1]?.clips[0]?.start).toBeCloseTo(1, 5);
  });

  it('trims clip start and end cleanly', () => {
    const spec = makeSpec();
    const trimStartDrag: DragState = {
      clipId: 'c2',
      mode: 'trim-start',
      originStart: 5,
      originDuration: 2,
      originTrackId: 't1',
      originClientX: 100,
      originClientY: 50,
    };
    const r1 = resolveDrag(spec, trimStartDrag, 150, 50, 100, 0, false, false);
    expect(r1.draftStart).toBeCloseTo(5.5, 5);
    expect(r1.draftDuration).toBeCloseTo(1.5, 5);
    const next1 = applyDragCommit(spec, r1);
    expect(next1.tracks[0]?.clips[1]?.start).toBeCloseTo(5.5, 5);

    const trimEndDrag: DragState = {
      clipId: 'c2',
      mode: 'trim-end',
      originStart: 5,
      originDuration: 2,
      originTrackId: 't1',
      originClientX: 100,
      originClientY: 50,
    };
    const r2 = resolveDrag(spec, trimEndDrag, 200, 50, 100, 0, false, false);
    expect(r2.draftDuration).toBeCloseTo(3.0, 5);
    const next2 = applyDragCommit(spec, r2);
    expect(next2.tracks[0]?.clips[1]?.duration).toBeCloseTo(3.0, 5);
  });
});
