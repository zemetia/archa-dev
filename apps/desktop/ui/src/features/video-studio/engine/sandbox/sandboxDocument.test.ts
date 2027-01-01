import { describe, expect, it } from 'vitest';
import { buildSandboxCsp, buildSandboxDocument } from './sandboxDocument';

const RUNTIME_URL = 'http://localhost:1420/assets/runtime.entry.js';

describe('buildSandboxCsp', () => {
  it('contains strict default-src, connect-src, img-src, style-src and scoped script-src', () => {
    const csp = buildSandboxCsp(RUNTIME_URL);
    expect(csp).toContain("default-src 'none'");
    expect(csp).toContain(`script-src 'unsafe-eval' ${RUNTIME_URL}`);
    expect(csp).toContain('img-src data: blob:');
    expect(csp).toContain("style-src 'unsafe-inline'");
    expect(csp).toContain("connect-src 'none'");
  });

  it('does not allow wildcard script sources or external connections', () => {
    const csp = buildSandboxCsp(RUNTIME_URL);
    expect(csp).not.toContain('script-src *');
    expect(csp).not.toContain('https:');
  });
});

describe('buildSandboxDocument', () => {
  it('embeds the CSP meta tag, a canvas, and exactly one classic runtime script tag', () => {
    const doc = buildSandboxDocument(RUNTIME_URL);
    expect(doc).toContain('<meta http-equiv="Content-Security-Policy"');
    expect(doc).toContain('<canvas id="stage"></canvas>');
    expect(doc).toContain(`<script src="${RUNTIME_URL}"></script>`);
    expect(doc).not.toContain('type="module"');
    expect(doc.match(/<script\b/g)?.length).toBe(1);
  });

  it('escapes HTML attribute characters in the runtime URL', () => {
    const tricky = 'http://localhost/a.js?x=1&y="2"';
    const doc = buildSandboxDocument(tricky);
    expect(doc).toContain('src="http://localhost/a.js?x=1&amp;y=&quot;2&quot;"');
  });
});
