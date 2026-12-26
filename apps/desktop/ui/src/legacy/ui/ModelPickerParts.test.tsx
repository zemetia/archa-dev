import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import { EffortSlider, FastToggle, Notice, Row, SearchBox, UpdateHint } from './ModelPickerParts';

/* No DOM library is installed, so these render to markup and check roles and aria; keyboard logic is in model-picker-logic.test.ts. */

const noop = () => {};

describe('SearchBox', () => {
  it('is a labelled combobox wired to the list', () => {
    const html = renderToStaticMarkup(<SearchBox value="" onChange={noop} listId="L" activeId="L-r2" />);
    expect(html).toContain('role="combobox"');
    expect(html).toContain('aria-controls="L"');
    expect(html).toContain('aria-activedescendant="L-r2"');
    expect(html).toContain('aria-label="Search all models and agents"');
    expect(html).toContain('placeholder="Search all models and agents..."');
  });
  it('has no active descendant when nothing is listed', () => {
    expect(renderToStaticMarkup(<SearchBox value="x" onChange={noop} listId="L" />)).not.toContain('aria-activedescendant');
  });
});

describe('Row', () => {
  it('is an option that reports selection', () => {
    const on = renderToStaticMarkup(<Row id="r" title="Sonnet 5.5" selected onPick={noop} />);
    expect(on).toContain('role="option"');
    expect(on).toContain('aria-selected="true"');
    expect(renderToStaticMarkup(<Row title="x" selected={false} onPick={noop} />)).toContain('aria-selected="false"');
  });
  it('a model that needs a newer CLI is disabled', () => {
    const html = renderToStaticMarkup(<Row title="Fable 5.2" selected={false} disabled onPick={noop} />);
    expect(html).toContain('disabled=""');
    expect(html).toContain('aria-disabled="true"');
  });
});

describe('EffortSlider', () => {
  const html = renderToStaticMarkup(<EffortSlider label="Sonnet 5.5" levels={['low', 'medium', 'high']} value="medium" onChange={noop} />);
  it('is a slider with the right range and text', () => {
    expect(html).toContain('role="slider"');
    expect(html).toContain('aria-label="Effort for Sonnet 5.5"');
    expect(html).toContain('aria-valuemin="0"');
    expect(html).toContain('aria-valuemax="2"');
    expect(html).toContain('aria-valuenow="1"');
    expect(html).toContain('aria-valuetext="Med"');
  });
  it('labels every level', () => {
    for (const l of ['Low', 'Med', 'High']) expect(html).toContain(`>${l}</span>`);
  });
  it('gives every level an equal column, whatever its label (2 to 6 levels)', () => {
    const all = ['low', 'medium', 'high', 'xhigh', 'max', 'low2'];
    for (let n = 2; n <= 6; n++) {
      const h = renderToStaticMarkup(<EffortSlider label="m" levels={all.slice(0, n)} value="low" onChange={noop} />);
      expect(h).toContain(`repeat(${n}, minmax(0, 1fr))`);
      expect((h.match(/data-level=/g) ?? []).length).toBe(n);
      expect(h).toContain(`left:${50 / n}%;right:${50 / n}%`);
    }
  });
});

describe('FastToggle, Notice, UpdateHint', () => {
  it('the fast toggle is a pressed button that says it is not guaranteed', () => {
    const html = renderToStaticMarkup(<FastToggle on onToggle={noop} />);
    expect(html).toContain('aria-pressed="true"');
    expect(html).toContain('may ignore it');
  });
  it('a notice shows its action', () => {
    expect(renderToStaticMarkup(<Notice title="Could not load models" body="boom" action="Retry" onAction={noop} />)).toContain('>Retry</button>');
  });
  it('the update hint shows the command and promises not to run it', () => {
    const html = renderToStaticMarkup(<UpdateHint command="claude update" label="Claude Code" copied={false} onCopied={noop} />);
    expect(html).toContain('claude update');
    expect(html).toContain('never updates a CLI for you');
  });
});
