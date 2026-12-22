import { describe, expect, it } from 'vitest';
import { colorToHex, hexToColor, type Paint } from '@archa/schema';
import { resolveHexCommit } from '../controls';
import { shapeSwatchStyle } from './ShapeToolbar';

describe('shapeSwatchStyle', () => {
  it('uses only longhand backgroundColor and backgroundImage when empty', () => {
    const style = shapeSwatchStyle(undefined);
    expect(style).not.toHaveProperty('background');
    expect(style.backgroundColor).toBe('transparent');
    expect(style.backgroundImage).toContain('linear-gradient');
  });

  it('uses only longhand backgroundColor and clears backgroundImage for solid fills', () => {
    const solid: Paint = { type: 'solid', color: hexToColor('#3b82f6'), visible: true };
    const style = shapeSwatchStyle(solid);
    expect(style).not.toHaveProperty('background');
    expect(style.backgroundColor).toBe(colorToHex(solid.color, true));
    expect(style.backgroundImage).toBe('none');
  });

  it('renders the real linear-gradient preview instead of a flat stop colour', () => {
    const top = { ...hexToColor('#1b2354'), a: 0 };
    const bottom = { ...hexToColor('#1b2354'), a: 0.851 };
    const grad: Paint = {
      type: 'linear-gradient',
      angle: 180,
      visible: true,
      stops: [
        { position: 0.3, color: top },
        { position: 1, color: bottom },
      ],
    };
    const style = shapeSwatchStyle(grad);
    expect(style).not.toHaveProperty('background');
    expect(style.backgroundColor).toBe('transparent');
    expect(style.backgroundImage).toContain('linear-gradient(180deg,');
    expect(style.backgroundImage).toContain('30%');
    expect(style.backgroundImage).toContain('100%');
  });

  it('renders radial-gradient previews using backgroundImage only', () => {
    const grad: Paint = {
      type: 'radial-gradient',
      center: { x: 0.5, y: 0.5 },
      radius: { x: 0.5, y: 0.5 },
      visible: true,
      stops: [
        { position: 0, color: hexToColor('#4f46e5') },
        { position: 1, color: { ...hexToColor('#4f46e5'), a: 0 } },
      ],
    };
    const style = shapeSwatchStyle(grad);
    expect(style).not.toHaveProperty('background');
    expect(style.backgroundColor).toBe('transparent');
    expect(style.backgroundImage).toContain('radial-gradient(');
  });

  it('does not show a fake solid white swatch for image fills', () => {
    const img: Paint = { type: 'image', src: 'asset:images/hero.jpg', fit: 'crop', scale: 1, opacity: 1, visible: true };
    const style = shapeSwatchStyle(img);
    expect(style).not.toHaveProperty('background');
    expect(style.backgroundColor).toBe('var(--color-panel-3)');
    expect(style.backgroundImage).toBe('none');
  });
});

describe('resolveHexCommit (no-op blur guard)', () => {
  it('returns null when hex and alpha are unchanged so gradients are not overwritten', () => {
    const stop = { ...hexToColor('#1b2354'), a: 0.851 };
    expect(resolveHexCommit('1B2354', stop)).toBeNull();
    expect(resolveHexCommit('#1b2354', stop)).toBeNull();
    expect(resolveHexCommit(' 1b2354 ', stop)).toBeNull();
  });

  it('returns null for invalid hex strings', () => {
    expect(resolveHexCommit('not-a-color', hexToColor('#1b2354'))).toBeNull();
  });

  it('commits a changed 6-digit hex while preserving current alpha', () => {
    const stop = { ...hexToColor('#1b2354'), a: 0.5 };
    const next = resolveHexCommit('3B82F6', stop);
    expect(next).not.toBeNull();
    expect(colorToHex(next!).toLowerCase()).toBe('#3b82f6');
    expect(next!.a).toBe(0.5);
  });

  it('commits an 8-digit hex with its explicit alpha', () => {
    const stop = { ...hexToColor('#1b2354'), a: 1 };
    const next = resolveHexCommit('1B235480', stop);
    expect(next).not.toBeNull();
    expect(next!.a).toBeCloseTo(0x80 / 255, 2);
  });
});
