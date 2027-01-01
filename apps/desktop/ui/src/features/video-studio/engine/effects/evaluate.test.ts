import type { ResolvedClip } from '../animation/resolve';
import { describe, expect, it } from 'vitest';
import { evaluateEffects } from './evaluate';

function makeResolved(effects: ResolvedClip['effects']): ResolvedClip {
  return {
    layout: { x: 0.5, y: 0.5, scale: 1, rotation: 0, opacity: 1 },
    volume: 1,
    params: {},
    effects,
  };
}

describe('evaluateEffects', () => {
  it('evaluates fadeIn and fadeOut combined', () => {
    const resolved = makeResolved([
      {
        effect: { id: 'f1', kind: 'fadeIn', variant: '', easing: '', params: {} },
        params: { duration: 1 },
      },
      {
        effect: { id: 'f2', kind: 'fadeOut', variant: '', easing: '', params: {} },
        params: { duration: 1 },
      },
    ]);
    expect(evaluateEffects(resolved, 0.5, 4).opacity).toBeCloseTo(0.5);
    expect(evaluateEffects(resolved, 2, 4).opacity).toBeCloseTo(1);
    expect(evaluateEffects(resolved, 3.75, 4).opacity).toBeCloseTo(0.25);
  });

  it('evaluates blur and colorGrade', () => {
    const resolved = makeResolved([
      {
        effect: { id: 'b1', kind: 'blur', variant: '', easing: '', params: {} },
        params: { amount: 0.4 },
      },
      {
        effect: { id: 'c1', kind: 'colorGrade', variant: '', easing: '', params: {} },
        params: { brightness: 1.2, contrast: 0.9, saturation: 1.5 },
      },
    ]);
    const style = evaluateEffects(resolved, 1, 2);
    expect(style.blur).toBe(0.4);
    expect(style.brightness).toBe(1.2);
    expect(style.contrast).toBe(0.9);
    expect(style.saturation).toBe(1.5);
  });

  it('evaluates kenBurns with linear easing', () => {
    const resolved = makeResolved([
      {
        effect: { id: 'k1', kind: 'kenBurns', variant: '', easing: 'linear', params: {} },
        params: {
          scaleFrom: 1,
          scaleTo: 2,
          panXFrom: 0,
          panXTo: 0.2,
          panYFrom: -0.1,
          panYTo: 0.1,
        },
      },
    ]);
    const mid = evaluateEffects(resolved, 2, 4);
    expect(mid.scale).toBeCloseTo(1.5);
    expect(mid.offsetX).toBeCloseTo(0.1);
    expect(mid.offsetY).toBeCloseTo(0);
  });

  it('evaluates textIn variants', () => {
    const slideUp = makeResolved([
      {
        effect: { id: 't1', kind: 'textIn', variant: 'slideUp', easing: 'linear', params: {} },
        params: { duration: 1 },
      },
    ]);
    expect(evaluateEffects(slideUp, 0.5, 4).offsetY).toBeCloseTo(0.04);
    expect(evaluateEffects(slideUp, 0.5, 4).opacity).toBeCloseTo(0.5);

    const slideDown = makeResolved([
      {
        effect: { id: 't2', kind: 'textIn', variant: 'slideDown', easing: 'linear', params: {} },
        params: { duration: 1 },
      },
    ]);
    expect(evaluateEffects(slideDown, 0.5, 4).offsetY).toBeCloseTo(-0.04);

    const pop = makeResolved([
      {
        effect: { id: 't3', kind: 'textIn', variant: 'pop', easing: 'linear', params: {} },
        params: { duration: 1 },
      },
    ]);
    expect(evaluateEffects(pop, 0.5, 4).scale).toBeCloseTo(0.8);

    const typewriter = makeResolved([
      {
        effect: { id: 't4', kind: 'textOut', variant: 'typewriter', easing: 'linear', params: {} },
        params: { duration: 1 },
      },
    ]);
    expect(evaluateEffects(typewriter, 3.7, 4).textReveal).toBeCloseTo(0.3);
  });
});
