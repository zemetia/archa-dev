import { describe, expect, it } from 'vitest';
import { createLatestRunner } from './latestRunner';

function deferred() {
  let resolve: () => void = () => undefined;
  const promise = new Promise<void>((r) => {
    resolve = r;
  });
  return { promise, resolve };
}

describe('createLatestRunner', () => {
  it('never runs two jobs at once and drops the superseded ones', async () => {
    const runner = createLatestRunner(() => undefined);
    const log: string[] = [];
    const gate = deferred();
    const first = runner.run(async () => {
      log.push('a:start');
      await gate.promise;
      log.push('a:end');
    });
    const second = runner.run(async () => {
      log.push('b');
    });
    const third = runner.run(async () => {
      log.push('c');
    });
    gate.resolve();
    await Promise.all([first, second, third]);
    expect(log).toEqual(['a:start', 'a:end', 'c']);
  });

  it('reports a failing job and keeps going', async () => {
    const errors: unknown[] = [];
    const runner = createLatestRunner((e) => errors.push(e));
    await runner.run(async () => {
      throw new Error('boom');
    });
    let ran = false;
    await runner.run(async () => {
      ran = true;
    });
    expect(errors).toHaveLength(1);
    expect(ran).toBe(true);
  });
});
