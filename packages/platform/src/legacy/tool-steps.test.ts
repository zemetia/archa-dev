import { describe, expect, it } from 'vitest';
import { createToolSteps } from './tool-steps';

describe('tool steps', () => {
  it('keeps the call label and input and adds result and duration', () => {
    let t = 1000;
    const steps = createToolSteps(() => t);
    steps.start('run-1', 'c1', { text: 'build · 7 nodes · Page', detail: '{"nodes":[]}', meta: { why: 'Whole page in one call', step: 1 } });
    t = 3500;
    const done = steps.finish('run-1', 'c1', { result: '{"created":7}', failed: false });
    expect(done).toEqual({
      text: 'build · 7 nodes · Page',
      detail: '{"nodes":[]}',
      why: 'Whole page in one call',
      step: 1,
      result: '{"created":7}',
      failed: false,
      durationMs: 2500,
    });
  });

  it('returns only the result for a call it never saw, and forgets finished calls', () => {
    const steps = createToolSteps(() => 0);
    expect(steps.finish('r', 'x', { result: 'ok', failed: false })).toEqual({ result: 'ok', failed: false });
    steps.start('r', 'y', { text: 'inspect' });
    steps.finish('r', 'y', { result: 'a', failed: false });
    expect(steps.finish('r', 'y', { result: 'b', failed: true })).toEqual({ result: 'b', failed: true });
  });

  it('keeps parallel runs apart and clears a stopped run', () => {
    const steps = createToolSteps(() => 0);
    steps.start('a', 'c', { text: 'from a' });
    steps.start('b', 'c', { text: 'from b' });
    expect(steps.finish('b', 'c', { result: '', failed: false }).text).toBe('from b');
    steps.clearRun('a');
    expect(steps.finish('a', 'c', { result: '', failed: false }).text).toBeUndefined();
  });
});
