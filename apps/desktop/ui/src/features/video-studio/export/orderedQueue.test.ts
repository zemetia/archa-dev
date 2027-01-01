import { describe, expect, it } from 'vitest';
import { OrderedQueue } from './orderedQueue';

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

describe('OrderedQueue', () => {
  it('runs tasks in push order even when later ones are faster', async () => {
    const q = new OrderedQueue(10);
    const seen: number[] = [];
    await q.push(async () => {
      await sleep(15);
      seen.push(1);
    });
    await q.push(async () => {
      seen.push(2);
    });
    await q.drain();
    expect(seen).toEqual([1, 2]);
  });

  it('makes the producer wait when the queue is full', async () => {
    const q = new OrderedQueue(1);
    let done = false;
    await q.push(async () => {
      await sleep(10);
      done = true;
    });
    expect(done).toBe(true);
  });

  it('rethrows the first failure and skips later tasks', async () => {
    const q = new OrderedQueue(5);
    let ran = false;
    await q.push(async () => {
      throw new Error('boom');
    });
    await expect(q.drain()).rejects.toThrow('boom');
    await expect(
      q.push(async () => {
        ran = true;
      }),
    ).rejects.toThrow('boom');
    expect(ran).toBe(false);
  });
});
