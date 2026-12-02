/*
 * Background job queue (blueprint RENDERING/05): exports run while the person keeps editing, at most
 * `limit` at a time; the rest wait as Queued. Pure — no store, no DOM — so it is tested on its own.
 * A run resolves to its result or CANCELLED; a throw marks the job failed and keeps it for Retry.
 */

export const CANCELLED = Symbol('cancelled');
export type JobState = 'queued' | 'running' | 'done' | 'failed' | 'cancelled';
export type JobProgress = { phase: string; done: number; total: number };
export type JobRun<R> = (ctx: { progress: (p: JobProgress) => void }) => Promise<R | typeof CANCELLED>;
export type Job<R> = { id: string; label: string; state: JobState; progress?: JobProgress; result?: R; error?: string; startedAt?: number };

type Entry<R> = { job: Job<R>; run: JobRun<R>; cancel: () => void };

export class JobQueue<R> {
  private entries: Array<Entry<R>> = [];

  constructor(private readonly limit: number, private readonly onChange: (jobs: Array<Job<R>>) => void, private readonly onSettled?: (job: Job<R>) => void) {}

  get jobs(): Array<Job<R>> { return this.entries.map((e) => e.job); }

  /** `cancel` asks a running job to stop; the run then resolves CANCELLED. */
  add(id: string, label: string, run: JobRun<R>, cancel: () => void = () => {}) {
    this.entries.push({ job: { id, label, state: 'queued' }, run, cancel });
    this.pump();
  }

  cancel(id: string) {
    const e = this.find(id);
    if (!e) return;
    if (e.job.state === 'queued') { this.patch(e, { state: 'cancelled' }); this.onSettled?.(e.job); }
    else if (e.job.state === 'running') e.cancel();
  }

  /** A failed or cancelled job runs again (same snapshot), back of the queue. */
  retry(id: string) {
    const e = this.find(id);
    if (!e || (e.job.state !== 'failed' && e.job.state !== 'cancelled')) return;
    this.entries = [...this.entries.filter((x) => x !== e), e];
    this.patch(e, { state: 'queued', error: undefined, progress: undefined });
    this.pump();
  }

  /** Forgets a finished job (its card goes away). Queued or running jobs stay. */
  dismiss(id: string) {
    const e = this.find(id);
    if (!e || e.job.state === 'queued' || e.job.state === 'running') return;
    this.entries = this.entries.filter((x) => x !== e);
    this.onChange(this.jobs);
  }

  private find(id: string) { return this.entries.find((e) => e.job.id === id); }

  private patch(e: Entry<R>, p: Partial<Job<R>>) {
    e.job = { ...e.job, ...p };
    this.onChange(this.jobs);
  }

  private pump() {
    let running = this.entries.filter((e) => e.job.state === 'running').length;
    for (const e of this.entries) {
      if (running >= this.limit) break;
      if (e.job.state !== 'queued') continue;
      running++;
      this.patch(e, { state: 'running', startedAt: Date.now() });
      void this.start(e);
    }
    this.onChange(this.jobs);
  }

  private async start(e: Entry<R>) {
    try {
      const r = await e.run({ progress: (p) => { if (e.job.state === 'running') this.patch(e, { progress: p }); } });
      this.patch(e, r === CANCELLED ? { state: 'cancelled' } : { state: 'done', result: r });
    } catch (err) {
      this.patch(e, { state: 'failed', error: (err as Error)?.message ?? String(err) });
    }
    this.onSettled?.(e.job);
    this.pump();
  }
}
