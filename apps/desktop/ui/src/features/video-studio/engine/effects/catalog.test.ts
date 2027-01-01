import { describe, expect, it } from 'vitest';
import {
  defaultEffectParams,
  effectInfo,
  effectsForClipKind,
  TEXT_VARIANTS,
  TRANSITION_DURATION,
  TRANSITION_OPTIONS,
} from './catalog';

describe('effects catalog', () => {
  it('returns info and defaults for an effect kind', () => {
    const kb = effectInfo('kenBurns');
    expect(kb.easing).toBe(true);
    expect(defaultEffectParams('kenBurns')).toEqual({
      scaleFrom: 1,
      scaleTo: 1.25,
      panXFrom: 0,
      panXTo: 0.05,
      panYFrom: 0,
      panYTo: 0,
    });
  });

  it('filters effects by clip kind', () => {
    const textKinds = effectsForClipKind('text').map((e) => e.kind);
    expect(textKinds).toContain('textIn');
    expect(textKinds).toContain('textOut');
    expect(textKinds).not.toContain('kenBurns');

    // Sound clips only get fades (ADR-0012).
    const audioKinds = effectsForClipKind('audio').map((e) => e.kind);
    expect(audioKinds).toEqual(['fadeIn', 'fadeOut']);
  });

  it('exposes transition options, durations, and text variants', () => {
    expect(TRANSITION_OPTIONS.map((t) => t.kind)).toEqual([
      'crossfade',
      'slideLeft',
      'slideRight',
      'wipeLeft',
      'wipeRight',
    ]);
    expect(TRANSITION_DURATION).toEqual({ min: 0.1, max: 3, default: 0.8 });
    expect(TEXT_VARIANTS).toEqual(['fade', 'slideUp', 'slideDown', 'pop', 'typewriter']);
  });
});
