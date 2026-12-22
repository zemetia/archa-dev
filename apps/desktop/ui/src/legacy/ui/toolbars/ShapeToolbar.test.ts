import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it, vi } from 'vitest';
import { colorToHex, hexToColor, type Paint } from '@archa/schema';
import { shapeSwatchStyle } from './ShapeToolbar';

describe('shapeSwatchStyle', () => {
  it('uses only longhand backgroundColor and backgroundImage when empty', () => {
    const style = shapeSwatchStyle(undefined, hexToColor('#ffffff'));
    expect(style).not.toHaveProperty('background');
    expect(style.backgroundColor).toBe('transparent');
    expect(style.backgroundImage).toContain('linear-gradient');
  });

  it('uses only longhand backgroundColor and clears backgroundImage when filled', () => {
    const solid: Paint = { type: 'solid', color: hexToColor('#3b82f6'), visible: true };
    const style = shapeSwatchStyle(solid, solid.color);
    expect(style).not.toHaveProperty('background');
    expect(style.backgroundColor).toBe(colorToHex(solid.color, true));
    expect(style.backgroundImage).toBe('none');
  });

  it('handles linear-gradient fills without mixing shorthand background and backgroundImage', () => {
    const stopColor = hexToColor('#1e293b');
    const grad: Paint = {
      type: 'linear-gradient',
      angle: 180,
      visible: true,
      stops: [
        { position: 0, color: stopColor },
        { position: 1, color: { ...stopColor, a: 0 } },
      ],
    };
    const errSpy = vi.spyOn(console, 'error').mockImplementation(() => {});
    const warnSpy = vi.spyOn(console, 'warn').mockImplementation(() => {});
    try {
      const emptyMarkup = renderToStaticMarkup(createElement('span', { style: shapeSwatchStyle(undefined, stopColor) }));
      const gradMarkup = renderToStaticMarkup(createElement('span', { style: shapeSwatchStyle(grad, stopColor) }));
      expect(emptyMarkup).toContain('background-color:transparent');
      expect(emptyMarkup).toContain('background-image:linear-gradient');
      expect(gradMarkup).toContain(`background-color:${colorToHex(stopColor, true)}`);
      expect(gradMarkup).toContain('background-image:none');
      expect(errSpy).not.toHaveBeenCalled();
      expect(warnSpy).not.toHaveBeenCalled();
    } finally {
      errSpy.mockRestore();
      warnSpy.mockRestore();
    }
  });
});
