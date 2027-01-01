import { describe, expect, it } from 'vitest';
import { fxKey, LAYOUT_KEYS, paramKey, parsePropertyKey, TEXT_KEYS } from './keys';

describe('animation keys', () => {
  it('loads layout and text keys from effects.json', () => {
    expect(LAYOUT_KEYS).toEqual(['x', 'y', 'scale', 'rotation', 'opacity']);
    expect(TEXT_KEYS).toEqual(['color']);
  });

  it('formats fx and param keys', () => {
    expect(fxKey('fx1', 'amount')).toBe('fx.fx1.amount');
    expect(paramKey('speed')).toBe('param.speed');
  });

  it('parses layout, color, param, and fx keys', () => {
    expect(parsePropertyKey('x')).toEqual({ kind: 'layout', key: 'x' });
    expect(parsePropertyKey('opacity')).toEqual({ kind: 'layout', key: 'opacity' });
    expect(parsePropertyKey('color')).toEqual({ kind: 'color' });
    expect(parsePropertyKey('param.zoom')).toEqual({ kind: 'param', key: 'zoom' });
    expect(parsePropertyKey('fx.e1.blur')).toEqual({
      kind: 'fx',
      effectId: 'e1',
      param: 'blur',
    });
  });

  it('returns null for invalid keys', () => {
    expect(parsePropertyKey('')).toBeNull();
    expect(parsePropertyKey('param.')).toBeNull();
    expect(parsePropertyKey('fx.')).toBeNull();
    expect(parsePropertyKey('fx.onlyId')).toBeNull();
    expect(parsePropertyKey('fx..amount')).toBeNull();
    expect(parsePropertyKey('fx.e1.')).toBeNull();
    expect(parsePropertyKey('unknown')).toBeNull();
  });
});
