import type { ChatQueued } from '@archa/protocol';

/** One message waiting for its conversation to finish the current turn. `params` is what to send. */
export interface QueueItem<P> extends ChatQueued {
  params: P;
}

/** How a turn ended; only a clean finish lets the queue carry on by itself. */
export type TurnEnd = 'finished' | 'failed' | 'stopped';

export interface QueueView {
  items: ChatQueued[];
  /** Waiting for the person: the last turn failed or was stopped, so nothing auto-sends. */
  paused: boolean;
}

interface ThreadQueue<P> {
  items: QueueItem<P>[];
  paused: boolean;
  /** A "send now" message: runs the moment the stopped turn settles, whatever way it ended. */
  handoff?: QueueItem<P>;
}

/**
 * Per-conversation message queues (pure state, no I/O).
 *
 * Rules:
 * - Order is kept; every thread has its own queue, so nothing leaks between chats.
 * - A turn that finishes cleanly starts the next queued message.
 * - A turn that fails or is stopped PAUSES the queue: nothing is sent silently. The person
 *   presses "Resume" (sends the next one) or clears the queue.
 * - "Send now" stops the turn and hands that one message over directly; it does not pause.
 */
export function createChatQueue<P>(options: { newId?: () => string; now?: () => number } = {}) {
  const threads = new Map<string, ThreadQueue<P>>();
  let seq = 0;
  const newId = options.newId ?? (() => `q-${Date.now().toString(36)}-${seq++}`);
  const now = options.now ?? Date.now;

  const of = (threadId: string): ThreadQueue<P> => {
    let t = threads.get(threadId);
    if (!t) {
      t = { items: [], paused: false };
      threads.set(threadId, t);
    }
    return t;
  };
  const tidy = (threadId: string) => {
    const t = threads.get(threadId);
    if (t && !t.items.length && !t.paused && !t.handoff) threads.delete(threadId);
  };
  const makeItem = (text: string, images: string[] | undefined, params: P): QueueItem<P> => ({
    id: newId(),
    text,
    ts: now(),
    ...(images?.length ? { images } : {}),
    params,
  });

  return {
    /** Adds a message at the end of the thread's queue. */
    enqueue(threadId: string, text: string, params: P, images?: string[]): QueueItem<P> {
      const item = makeItem(text, images, params);
      of(threadId).items.push(item);
      return item;
    },
    /** Changes the text of a waiting message. `false` when it is gone. */
    edit(threadId: string, id: string, text: string): boolean {
      const item = threads.get(threadId)?.items.find((i) => i.id === id);
      if (!item || !text.trim()) return false;
      item.text = text;
      return true;
    },
    remove(threadId: string, id: string): boolean {
      const t = threads.get(threadId);
      const at = t ? t.items.findIndex((i) => i.id === id) : -1;
      if (!t || at < 0) return false;
      t.items.splice(at, 1);
      if (!t.items.length) t.paused = false;
      tidy(threadId);
      return true;
    },
    clear(threadId: string): void {
      threads.delete(threadId);
    },
    /** Takes a queued message out to run right now, once the running turn has ended. */
    sendNow(threadId: string, id: string): QueueItem<P> | undefined {
      const t = threads.get(threadId);
      const at = t ? t.items.findIndex((i) => i.id === id) : -1;
      if (!t || at < 0) return undefined;
      const [item] = t.items.splice(at, 1);
      t.handoff = item;
      return item;
    },
    /** A message typed with "send now" that was never queued: same hand-over. */
    handOff(threadId: string, text: string, params: P, images?: string[]): QueueItem<P> {
      const item = makeItem(text, images, params);
      of(threadId).handoff = item;
      return item;
    },
    /** Unpauses and takes the next message (if any) to send. */
    resume(threadId: string): QueueItem<P> | undefined {
      const t = threads.get(threadId);
      if (!t) return undefined;
      t.paused = false;
      const next = t.items.shift();
      tidy(threadId);
      return next;
    },
    /** A turn of this thread ended; returns the message that must start now, if any. */
    settled(threadId: string, end: TurnEnd): QueueItem<P> | undefined {
      const t = threads.get(threadId);
      if (!t) return undefined;
      if (t.handoff) {
        const item = t.handoff;
        delete t.handoff;
        tidy(threadId);
        return item;
      }
      if (!t.items.length) return undefined;
      if (end !== 'finished' || t.paused) {
        t.paused = true;
        return undefined;
      }
      const next = t.items.shift();
      tidy(threadId);
      return next;
    },
    view(threadId: string): QueueView {
      const t = threads.get(threadId);
      return {
        items: (t?.items ?? []).map(({ params: _params, ...shown }) => shown),
        paused: t?.paused ?? false,
      };
    },
    isBusyHandoff: (threadId: string): boolean => Boolean(threads.get(threadId)?.handoff),
  };
}

export type ChatQueue<P> = ReturnType<typeof createChatQueue<P>>;
