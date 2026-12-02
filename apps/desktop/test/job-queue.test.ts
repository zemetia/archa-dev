import { describe, expect, it } from 'vitest';
import { CANCELLED, JobQueue, type Job } from '../src/renderer/lib/job-queue';

/* Background exports (blueprint RENDERING/05): parallel cap, queue, cancel, failure + retry. */

/** A run that waits until the test resolves, rejects or cancels it. */
function gate() {
  let resolve!: (v: string | typeof CANCELLED) => void, reject!: (e: Error) => void;
  const done = new Promise<string | typeof CANCELLED>((res, rej) => { resolve = res; reject = rej; });
  return { run: () => done, resolve, reject, cancel: () => resolve(CANCELLED) };
}
const tick = () => new Promise((r) => setTimeout(r, 0));
const states = (jobs: Array<Job<string>>) => jobs.map((j) => `${j.id}:${j.state}`).join(' ');

describe('JobQueue', () => {
  it('runs at most two at a time and starts the next when one ends', async () => {
    let jobs: Array<Job<string>> = [];
    const q = new JobQueue<string>(2, (j) => { jobs = j; });
    const g = [gate(), gate(), gate()];
    for (const [i, x] of g.entries()) q.add(`j${i}`, `File ${i}.pdf`, x.run, x.cancel);
    expect(states(jobs)).toBe('j0:running j1:running j2:queued');
    g[0]!.resolve('a');
    await tick();
    expect(states(jobs)).toBe('j0:done j1:running j2:running');
    expect(jobs[0]!.result).toBe('a');
  });

  it('cancels a queued job at once and a running job through its cancel hook', async () => {
    let jobs: Array<Job<string>> = [];
    const settled: string[] = [];
    const q = new JobQueue<string>(1, (j) => { jobs = j; }, (j) => settled.push(`${j.id}:${j.state}`));
    const a = gate(), b = gate();
    q.add('a', 'A', a.run, a.cancel);
    q.add('b', 'B', b.run, b.cancel);
    q.cancel('b');
    expect(states(jobs)).toBe('a:running b:cancelled');
    q.cancel('a');
    await tick();
    expect(states(jobs)).toBe('a:cancelled b:cancelled');
    expect(settled).toEqual(['b:cancelled', 'a:cancelled']);
  });

  it('keeps a failed job with its error, and retry runs it again', async () => {
    let jobs: Array<Job<string>> = [];
    const q = new JobQueue<string>(2, (j) => { jobs = j; });
    let attempt = 0;
    q.add('x', 'X.pdf', async () => { attempt++; if (attempt === 1) throw new Error('disk full'); return 'ok'; });
    await tick();
    expect(jobs[0]).toMatchObject({ state: 'failed', error: 'disk full' });
    q.retry('x');
    await tick();
    expect(jobs[0]).toMatchObject({ state: 'done', result: 'ok' });
    q.dismiss('x');
    expect(jobs).toEqual([]);
  });

  it('reports progress only while running, and never dismisses a live job', async () => {
    let jobs: Array<Job<string>> = [];
    const q = new JobQueue<string>(1, (j) => { jobs = j; });
    const g = gate();
    let report!: (p: { phase: string; done: number; total: number }) => void;
    q.add('p', 'P', (ctx) => { report = ctx.progress; return g.run(); }, g.cancel);
    report({ phase: 'page', done: 2, total: 6 });
    expect(jobs[0]!.progress).toEqual({ phase: 'page', done: 2, total: 6 });
    q.dismiss('p');
    expect(jobs).toHaveLength(1);
    g.resolve('done');
    await tick();
    report({ phase: 'page', done: 6, total: 6 });
    expect(jobs[0]!.progress?.done).toBe(2);
  });
});
