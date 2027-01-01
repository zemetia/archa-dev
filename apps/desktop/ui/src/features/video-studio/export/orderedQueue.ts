/**
 * Runs async tasks strictly one after another while the producer keeps going, and makes the producer wait once
 * `limit` tasks are queued. Frames must reach FFmpeg in order, but rendering frame n+1 can overlap sending frame n.
 */
export class OrderedQueue {
  private tail: Promise<void> = Promise.resolve();
  private queued = 0;
  private failure: unknown;

  constructor(private readonly limit: number) {}

  /** Queues `task`; resolves when there is room for the next one. Rethrows the first task failure. */
  async push(task: () => Promise<void>): Promise<void> {
    this.rethrow();
    this.queued += 1;
    const run = this.tail.then(async () => {
      if (this.failure !== undefined) return;
      try {
        await task();
      } catch (e) {
        this.failure = e;
      } finally {
        this.queued -= 1;
      }
    });
    this.tail = run;
    if (this.queued >= this.limit) await run;
    this.rethrow();
  }

  /** Waits for everything queued; rethrows the first failure. */
  async drain(): Promise<void> {
    await this.tail;
    this.rethrow();
  }

  private rethrow(): void {
    if (this.failure !== undefined) throw this.failure;
  }
}
