import { describe, expect, it } from 'vitest';
import { validateSceneCode } from './validateScene';

describe('validateSceneCode', () => {
  it('requires renderAt to be defined', () => {
    expect(validateSceneCode('function renderAt(t, ctx) { ctx.mesh.rotation.y = t; }')).toEqual([]);
    expect(validateSceneCode('const renderAt = (t, ctx) => {};')).toEqual([]);
    expect(validateSceneCode('const renderAt=(t, ctx) => {};')).toEqual([]);
    expect(validateSceneCode('function setup() {}').length).toBeGreaterThan(0);
  });

  it('rejects clocks and network calls', () => {
    const code = "function renderAt(t){ fetch('x'); const n = Date.now(); Math.random(); }";
    const issues = validateSceneCode(code);
    expect(issues).toHaveLength(3);
  });

  it('ignores comments', () => {
    const code = '// never use Date.now\n/* fetch( */ function renderAt(t){}';
    expect(validateSceneCode(code)).toEqual([]);
  });

  it('keeps comment markers inside string and template literals intact', () => {
    const code = 'function renderAt(t){ const s = "/*"; return fetch(s); }';
    expect(validateSceneCode(code)).toHaveLength(1);
    const tpl = 'function renderAt(t){ const s = `// not a comment`; return Math.random(); }';
    expect(validateSceneCode(tpl)).toHaveLength(1);
  });

  it('enforces the byte size limit', () => {
    const huge = `function renderAt(t){}\n${'a'.repeat(200_001)}`;
    const issues = validateSceneCode(huge);
    expect(issues.some((msg) => msg.includes('bytes'))).toBe(true);
  });
});
