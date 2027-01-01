import { describe, expect, it } from 'vitest';
import { makeImageClip, makeSpec, makeTrack } from './fixtures';
import { newId, usedClipIds, usedTrackIds } from './ids';

describe('ids', () => {
  it('picks the smallest unused positive integer suffix', () => {
    expect(newId('t', new Set())).toBe('t-1');
    expect(newId('t', new Set(['t-1', 't-3']))).toBe('t-2');
    expect(newId('c-a', new Set(['c-a-1', 'c-a-2']))).toBe('c-a-3');
  });

  it('collects used clip and track ids', () => {
    const spec = makeSpec(
      [],
      [
        makeTrack('t1', [makeImageClip('c-1', 0, 1), makeImageClip('c-2', 1, 1)]),
        makeTrack('t2', [makeImageClip('c-3', 0, 2)]),
      ],
    );
    expect([...usedTrackIds(spec)]).toEqual(['t1', 't2']);
    expect([...usedClipIds(spec)]).toEqual(['c-1', 'c-2', 'c-3']);
  });
});
