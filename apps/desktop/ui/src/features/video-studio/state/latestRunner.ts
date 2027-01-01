/**
 * Runs async jobs one at a time; while one is running only the most recent request waits, older ones are dropped.
 * The preview uses it so two renders never load shots into the sandbox at the same time (the sandbox supports one
 * `loadShot` at a time) and a fast scrub only renders the frame the person stopped on.
 */
export interface LatestRunner {
  /** Queues `job`; resolves when it ran or was replaced by a newer request. */
  run: (job: () => Promise<void>) => Promise<void>;
}

export function createLatestRunner(onError: (error: unknown) => void): LatestRunner {
  let running = false;
  let pending: { job: () => Promise<void>; done: () => void } | null = null;

  const drain = async (): Promise<void> => {
    running = true;
    while (pending) {
      const next = pending;
      pending = null;
      try {
        await next.job();
      } catch (error) {
        onError(error);
      } finally {
        next.done();
      }
    }
    running = false;
  };

  return {
    run: (job) =>
      new Promise<void>((resolve) => {
        pending?.done();
        pending = { job, done: resolve };
        if (!running) void drain();
      }),
  };
}
