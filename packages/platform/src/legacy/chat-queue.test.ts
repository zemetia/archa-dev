import { describe, expect, it } from 'vitest';
import { createChatQueue } from './chat-queue';

const make = () => {
  let n = 0;
  return createChatQueue<string>({ newId: () => `q${++n}`, now: () => 1 });
};

describe('chat queue', () => {
  it('keeps order and runs the next item after a clean finish', () => {
    const q = make();
    q.enqueue('t', 'one', 'p1');
    q.enqueue('t', 'two', 'p2');
    expect(q.view('t').items.map((i) => i.text)).toEqual(['one', 'two']);
    expect(q.settled('t', 'finished')?.params).toBe('p1');
    expect(q.settled('t', 'finished')?.params).toBe('p2');
    expect(q.settled('t', 'finished')).toBeUndefined();
    expect(q.view('t')).toEqual({ items: [], paused: false });
  });

  it('keeps conversations apart', () => {
    const q = make();
    q.enqueue('a', 'for a', 'pa');
    q.enqueue('b', 'for b', 'pb');
    expect(q.settled('b', 'finished')?.params).toBe('pb');
    expect(q.view('a').items).toHaveLength(1);
  });

  it('pauses after a failed or stopped turn instead of sending silently', () => {
    for (const end of ['failed', 'stopped'] as const) {
      const q = make();
      q.enqueue('t', 'one', 'p1');
      q.enqueue('t', 'two', 'p2');
      expect(q.settled('t', end)).toBeUndefined();
      expect(q.view('t').paused).toBe(true);
      expect(q.view('t').items).toHaveLength(2);
      expect(q.settled('t', 'finished')).toBeUndefined(); // still paused
      expect(q.resume('t')?.params).toBe('p1');
      expect(q.view('t').paused).toBe(false);
      expect(q.settled('t', 'finished')?.params).toBe('p2');
    }
  });

  it('send now hands one item over even when the turn was stopped, without pausing', () => {
    const q = make();
    q.enqueue('t', 'one', 'p1');
    const second = q.enqueue('t', 'two', 'p2');
    expect(q.sendNow('t', second.id)?.params).toBe('p2');
    expect(q.view('t').items.map((i) => i.text)).toEqual(['one']);
    expect(q.settled('t', 'stopped')?.params).toBe('p2');
    expect(q.view('t').paused).toBe(false);
    expect(q.settled('t', 'finished')?.params).toBe('p1');
  });

  it('hands over a message that was never queued', () => {
    const q = make();
    q.handOff('t', 'now', 'pn');
    expect(q.settled('t', 'stopped')?.params).toBe('pn');
  });

  it('edits, removes and clears', () => {
    const q = make();
    const a = q.enqueue('t', 'one', 'p1');
    const b = q.enqueue('t', 'two', 'p2');
    expect(q.edit('t', a.id, 'uno')).toBe(true);
    expect(q.edit('t', a.id, '   ')).toBe(false);
    expect(q.edit('t', 'nope', 'x')).toBe(false);
    expect(q.view('t').items[0]?.text).toBe('uno');
    expect(q.remove('t', b.id)).toBe(true);
    q.settled('t', 'failed');
    expect(q.view('t').paused).toBe(true);
    q.clear('t');
    expect(q.view('t')).toEqual({ items: [], paused: false });
  });

  it('unpauses when the last waiting item is removed', () => {
    const q = make();
    const a = q.enqueue('t', 'one', 'p1');
    q.settled('t', 'stopped');
    q.remove('t', a.id);
    expect(q.view('t').paused).toBe(false);
  });

  it('does not expose params in the view and keeps images', () => {
    const q = make();
    q.enqueue('t', 'x', 'secret', ['thumb']);
    const item = q.view('t').items[0];
    expect(item).not.toHaveProperty('params');
    expect(item?.images).toEqual(['thumb']);
  });
});
