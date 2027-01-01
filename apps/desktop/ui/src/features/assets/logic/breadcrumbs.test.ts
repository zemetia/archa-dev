import { describe, expect, it } from 'vitest';
import { breadcrumbs, parentPath } from './breadcrumbs';

describe('breadcrumbs', () => {
  it('returns root crumb for empty path', () => {
    expect(breadcrumbs('')).toEqual([{ label: 'Assets', path: '' }]);
  });

  it('builds cumulative crumbs for nested paths', () => {
    expect(breadcrumbs('brand/icons/svg')).toEqual([
      { label: 'Assets', path: '' },
      { label: 'brand', path: 'brand' },
      { label: 'icons', path: 'brand/icons' },
      { label: 'svg', path: 'brand/icons/svg' },
    ]);
  });

  it('ignores extra slashes', () => {
    expect(breadcrumbs('/brand//icons/')).toEqual([
      { label: 'Assets', path: '' },
      { label: 'brand', path: 'brand' },
      { label: 'icons', path: 'brand/icons' },
    ]);
  });
});

describe('parentPath', () => {
  it('returns empty string for root and top-level paths', () => {
    expect(parentPath('')).toBe('');
    expect(parentPath('brand')).toBe('');
  });

  it('returns parent directory for nested paths', () => {
    expect(parentPath('brand/icons')).toBe('brand');
    expect(parentPath('brand/icons/logo.svg')).toBe('brand/icons');
  });
});
