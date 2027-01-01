import { describe, expect, it } from 'vitest';
import {
  canRedo,
  canUndo,
  createHistory,
  pushHistory,
  redoHistory,
  resetHistory,
  undoHistory,
} from './history';

describe('history', () => {
  it('supports push, undo, redo, and ignores identical reference', () => {
    const a = { v: 1 };
    const b = { v: 2 };
    const c = { v: 3 };
    let h = createHistory(a);
    expect(canUndo(h)).toBe(false);
    expect(canRedo(h)).toBe(false);
    expect(pushHistory(h, a)).toBe(h);

    h = pushHistory(h, b, { now: 100 });
    h = pushHistory(h, c, { now: 200 });
    expect(canUndo(h)).toBe(true);
    h = undoHistory(h);
    expect(h.present).toBe(b);
    expect(canRedo(h)).toBe(true);
    h = redoHistory(h);
    expect(h.present).toBe(c);
    expect(canRedo(h)).toBe(false);

    h = resetHistory(h, a);
    expect(h.past).toHaveLength(0);
    expect(h.future).toHaveLength(0);
    expect(h.present).toBe(a);
  });

  it('coalesces pushes with the same key within 1000ms', () => {
    let h = createHistory({ v: 0 });
    h = pushHistory(h, { v: 1 }, { key: 'drag', now: 1000 });
    h = pushHistory(h, { v: 2 }, { key: 'drag', now: 1500 });
    expect(h.past).toEqual([{ v: 0 }]);
    expect(h.present).toEqual({ v: 2 });

    // After 1000ms, creates a new history entry.
    h = pushHistory(h, { v: 3 }, { key: 'drag', now: 2600 });
    expect(h.past).toEqual([{ v: 0 }, { v: 2 }]);
  });

  it('caps past length at 100', () => {
    let h = createHistory({ v: 0 });
    for (let i = 1; i <= 120; i += 1) {
      h = pushHistory(h, { v: i }, { now: i * 2000 });
    }
    expect(h.past).toHaveLength(100);
    expect(h.past[0]).toEqual({ v: 20 });
    expect(h.present).toEqual({ v: 120 });
  });
});
