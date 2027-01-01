import { describe, expect, it } from 'vitest';
import { combineStyles, IDENTITY_STYLE, isIdentityStyle } from './style';

describe('LayerStyle', () => {
  it('recognizes the identity style', () => {
    expect(isIdentityStyle(IDENTITY_STYLE)).toBe(true);
    expect(isIdentityStyle({ ...IDENTITY_STYLE, opacity: 0.9 })).toBe(false);
    expect(isIdentityStyle({ ...IDENTITY_STYLE, reveal: { x0: 0, x1: 0.5 } })).toBe(false);
  });

  it('combines two styles according to composition rules', () => {
    const a = {
      opacity: 0.5,
      offsetX: 0.1,
      offsetY: -0.05,
      scale: 1.5,
      rotation: 10,
      blur: 0.2,
      brightness: 1.2,
      contrast: 1.1,
      saturation: 0.8,
      textReveal: 0.7,
      reveal: { x0: 0.1, x1: 0.9 },
    };
    const b = {
      opacity: 0.8,
      offsetX: -0.2,
      offsetY: 0.1,
      scale: 2,
      rotation: 15,
      blur: 0.5,
      brightness: 0.5,
      contrast: 2,
      saturation: 0.5,
      textReveal: 0.4,
      reveal: { x0: 0.3, x1: 0.8 },
    };
    const combined = combineStyles(a, b);
    expect(combined.opacity).toBeCloseTo(0.4);
    expect(combined.offsetX).toBeCloseTo(-0.1);
    expect(combined.offsetY).toBeCloseTo(0.05);
    expect(combined.scale).toBeCloseTo(3);
    expect(combined.rotation).toBe(25);
    expect(combined.blur).toBe(0.5);
    expect(combined.brightness).toBeCloseTo(0.6);
    expect(combined.contrast).toBeCloseTo(2.2);
    expect(combined.saturation).toBeCloseTo(0.4);
    expect(combined.textReveal).toBe(0.4);
    expect(combined.reveal).toEqual({ x0: 0.3, x1: 0.8 });
  });

  it('preserves a single reveal window when the other is null', () => {
    const withReveal = { ...IDENTITY_STYLE, reveal: { x0: 0.2, x1: 1 } };
    expect(combineStyles(IDENTITY_STYLE, withReveal).reveal).toEqual({ x0: 0.2, x1: 1 });
    expect(combineStyles(withReveal, IDENTITY_STYLE).reveal).toEqual({ x0: 0.2, x1: 1 });
  });
});
