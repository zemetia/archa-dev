import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import { EffortControl } from './EffortControl';
import { dotCenters, effortLabel, fillShare, levelAtFraction, normalizeEffortOptions, sliderKey } from './effort-logic';

describe('effort-logic', () => {
  it('normalizes string levels and custom options', () => {
    expect(normalizeEffortOptions(['low', 'medium', { value: 'turbo', label: 'Turbo' }])).toEqual([
      { value: 'low', label: 'Low' },
      { value: 'medium', label: 'Med' },
      { value: 'turbo', label: 'Turbo' },
    ]);
  });

  it('uses custom label map when provided', () => {
    expect(effortLabel('minimal', { minimal: 'Min' })).toBe('Min');
    expect(effortLabel('unknown')).toBe('unknown');
  });

  it('computes equal dot centers and fill shares', () => {
    expect(dotCenters(4)).toEqual([12.5, 37.5, 62.5, 87.5]);
    expect(fillShare(0, 1)).toBe(0);
    expect(fillShare(1, 3)).toBe(0.5);
    expect(fillShare(2, 3)).toBe(1);
  });

  it('maps fractions and keyboard keys safely', () => {
    expect(levelAtFraction(-1, 3)).toBe(0);
    expect(levelAtFraction(0.5, 4)).toBe(2);
    expect(levelAtFraction(1.5, 4)).toBe(3);
    expect(sliderKey('ArrowRight', 1, 3)).toBe(2);
    expect(sliderKey('ArrowLeft', 0, 3)).toBe(0);
    expect(sliderKey('Home', 2, 3)).toBe(0);
    expect(sliderKey('End', 0, 3)).toBe(2);
    expect(sliderKey('Enter', 1, 3)).toBeNull();
  });
});

describe('EffortControl', () => {
  it('renders segmented variant with radiogroup semantics', () => {
    const html = renderToStaticMarkup(
      <EffortControl variant="segmented" label="Model X" levels={['low', 'medium', 'high']} value="high" onChange={() => {}} />,
    );
    expect(html).toContain('role="radiogroup"');
    expect(html).toContain('aria-label="Effort for Model X"');
    expect(html).toContain('data-level="high"');
    expect(html).toContain('aria-checked="true"');
  });

  it('returns empty markup when levels list is empty', () => {
    expect(renderToStaticMarkup(<EffortControl label="M" levels={[]} value="" onChange={() => {}} />)).toBe('');
  });
});
