import type { GlossaryEntry } from '@archa/platform';
import { describe, expect, it } from 'vitest';
import {
  clampFocusIndex,
  computeVirtualWindow,
  formatCategoryLabel,
  formatGlossaryBadgeLabel,
  formatGlossaryBlock,
  formatGlossaryExpansion,
  GLOSSARY_BLOCK_HEADING,
  glossaryKeyAction,
  toggleSelectedId,
  trapTabIndex,
} from './glossary-logic';

const sampleEntry: GlossaryEntry = {
  id: 'svg-effect-linear-gradient',
  term: 'SVG <linearGradient>',
  aliases: ['linear gradient fill'],
  domain: 'design',
  category: 'svg-vector',
  subcategory: 'gradients',
  short: 'Smooth directional color ramp inside defs',
  definition: 'Interpolates stop colors along a straight vector axis.',
  prompt_snippet: 'Define <linearGradient id="g" x1="0" y1="0" x2="1" y2="1">.',
  avoid: 'Avoid colliding generic id="grad" values.',
  related: ['svg-defs'],
  tags: ['svg', 'gradients'],
  sources: ['https://developer.mozilla.org/docs/Web/SVG/Element/linearGradient'],
};

describe('glossary-logic', () => {
  it('formats badge labels from entry term', () => {
    expect(formatGlossaryBadgeLabel(sampleEntry)).toBe('SVG <linearGradient>');
  });

  it('expands compact and full glossary text', () => {
    const compact = formatGlossaryExpansion(sampleEntry, 'compact');
    expect(compact).toContain('SVG <linearGradient>');
    expect(compact).toContain('Definition:');
    expect(compact).toContain('Guidance:');
    expect(compact).not.toContain('Avoid:');

    const full = formatGlossaryExpansion(sampleEntry, 'full');
    expect(full).toContain('Avoid: Avoid colliding generic id="grad" values.');
    expect(full).toContain('Aliases: linear gradient fill');
    expect(full).toContain('Tags: svg, gradients');
  });

  it('toggles selected IDs immutably', () => {
    const initial = ['a', 'b'];
    expect(toggleSelectedId(initial, 'c')).toEqual(['a', 'b', 'c']);
    expect(toggleSelectedId(initial, 'a')).toEqual(['b']);
    expect(initial).toEqual(['a', 'b']);
  });

  it('humanizes category slugs including acronyms', () => {
    expect(formatCategoryLabel('svg-vector')).toBe('SVG Vector');
    expect(formatCategoryLabel('nosql-models')).toBe('NoSQL Models');
    expect(formatCategoryLabel('ux-interaction')).toBe('UX Interaction');
    expect(formatCategoryLabel('keys-constraints')).toBe('Keys Constraints');
  });

  it('computes fixed-height virtual windows accurately', () => {
    const empty = computeVirtualWindow(0, 0, 400, 68);
    expect(empty).toEqual({ startIndex: 0, endIndex: 0, offsetTop: 0, totalHeight: 0 });

    const win = computeVirtualWindow(200, 680, 340, 68, 2);
    expect(win.startIndex).toBe(8);
    expect(win.endIndex).toBe(17);
    expect(win.offsetTop).toBe(8 * 68);
    expect(win.totalHeight).toBe(200 * 68);
  });

  it('clamps keyboard focus index', () => {
    expect(clampFocusIndex(0, 0)).toBe(-1);
    expect(clampFocusIndex(-3, 5)).toBe(0);
    expect(clampFocusIndex(10, 5)).toBe(4);
    expect(clampFocusIndex(2, 5)).toBe(2);
  });

  it('builds one glossary block per distinct entry, full mode winning', () => {
    expect(formatGlossaryBlock([])).toBe('');
    const other: GlossaryEntry = { ...sampleEntry, id: 'svg-defs', term: 'SVG <defs>' };
    const block = formatGlossaryBlock([
      { entry: sampleEntry, expandMode: 'compact' },
      { entry: other, expandMode: 'compact' },
      { entry: sampleEntry, expandMode: 'full' },
    ]);
    expect(block.startsWith(GLOSSARY_BLOCK_HEADING)).toBe(true);
    expect(block.split('**SVG <linearGradient>**')).toHaveLength(2);
    expect(block).toContain('Avoid: Avoid colliding');
    expect(block.indexOf('linearGradient')).toBeLessThan(block.indexOf('SVG <defs>'));
  });

  it('maps keys to dialog actions without hijacking buttons', () => {
    const search = { inSearch: true, inList: false };
    const list = { inSearch: false, inList: true };
    const button = { inSearch: false, inList: false };
    expect(glossaryKeyAction('Escape', button)).toBe('close');
    expect(glossaryKeyAction('Enter', button)).toBeNull();
    expect(glossaryKeyAction(' ', button)).toBeNull();
    expect(glossaryKeyAction('ArrowDown', button)).toBeNull();
    expect(glossaryKeyAction('ArrowDown', search)).toBe('next');
    expect(glossaryKeyAction('ArrowUp', search)).toBe('prev');
    expect(glossaryKeyAction('Enter', search)).toBe('toggle');
    expect(glossaryKeyAction(' ', search)).toBeNull();
    expect(glossaryKeyAction('Home', search)).toBeNull();
    expect(glossaryKeyAction(' ', list)).toBe('toggle');
    expect(glossaryKeyAction('Home', list)).toBe('first');
    expect(glossaryKeyAction('End', list)).toBe('last');
  });

  it('wraps Tab focus inside the dialog', () => {
    expect(trapTabIndex(4, 5, false)).toBe(0);
    expect(trapTabIndex(0, 5, true)).toBe(4);
    expect(trapTabIndex(2, 5, false)).toBeNull();
    expect(trapTabIndex(-1, 5, false)).toBe(0);
    expect(trapTabIndex(-1, 5, true)).toBe(4);
    expect(trapTabIndex(0, 0, false)).toBeNull();
  });
});
