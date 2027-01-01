export interface History<T> {
  past: T[];
  present: T;
  future: T[];
  lastKey: string | null;
  lastAt: number;
}

const MAX_HISTORY = 100;
const COALESCE_MS = 1000;

export function createHistory<T>(present: T): History<T> {
  return {
    past: [],
    present,
    future: [],
    lastKey: null,
    lastAt: 0,
  };
}

export function pushHistory<T>(
  h: History<T>,
  next: T,
  opts?: { key?: string; now?: number },
): History<T> {
  if (next === h.present) return h;

  const key = opts?.key ?? null;
  const now = opts?.now ?? Date.now();
  const canCoalesce = key !== null && key === h.lastKey && now - h.lastAt < COALESCE_MS;

  if (canCoalesce) {
    return {
      past: h.past,
      present: next,
      future: [],
      lastKey: key,
      lastAt: now,
    };
  }

  const nextPast = [...h.past, h.present];
  const past =
    nextPast.length > MAX_HISTORY ? nextPast.slice(nextPast.length - MAX_HISTORY) : nextPast;
  return {
    past,
    present: next,
    future: [],
    lastKey: key,
    lastAt: now,
  };
}

export function undoHistory<T>(h: History<T>): History<T> {
  const previous = h.past[h.past.length - 1];
  if (h.past.length === 0 || previous === undefined) return h;
  return {
    past: h.past.slice(0, -1),
    present: previous,
    future: [h.present, ...h.future],
    lastKey: null,
    lastAt: 0,
  };
}

export function redoHistory<T>(h: History<T>): History<T> {
  const next = h.future[0];
  if (h.future.length === 0 || next === undefined) return h;
  return {
    past: [...h.past, h.present],
    present: next,
    future: h.future.slice(1),
    lastKey: null,
    lastAt: 0,
  };
}

export function canUndo<T>(h: History<T>): boolean {
  return h.past.length > 0;
}

export function canRedo<T>(h: History<T>): boolean {
  return h.future.length > 0;
}

export function resetHistory<T>(_h: History<T>, present: T): History<T> {
  return createHistory(present);
}
