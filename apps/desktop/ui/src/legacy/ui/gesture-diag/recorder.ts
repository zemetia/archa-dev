/** One captured input event, reduced to what matters when debugging pinch/zoom. */
export type DiagEvent = {
  /** Milliseconds since the recorder started. */
  at: number;
  kind: 'wheel' | 'pointer' | 'touch' | 'gesture';
  /** Event type, e.g. `wheel`, `pointerdown`, `touchmove`, `gesturechange`. */
  type: string;
  /** One-line, human-readable detail. */
  detail: string;
};

/** Display form of one settings value: null = not exposed, empty list = none found. */
export const fmtValue = (v: unknown): string =>
  v === null || v === undefined
    ? 'n/a'
    : Array.isArray(v)
      ? v.length
        ? v.join(', ')
        : '(none)'
      : String(v);

const round = (n: number) => Math.round(n * 100) / 100;

/** Describes a wheel event. A trackpad pinch shows up here as `ctrl=true` with a small fractional deltaY. */
export function describeWheel(e: {
  deltaX: number;
  deltaY: number;
  deltaMode: number;
  ctrlKey: boolean;
  metaKey?: boolean;
  defaultPrevented: boolean;
}): string {
  return `dx=${round(e.deltaX)} dy=${round(e.deltaY)} mode=${e.deltaMode} ctrl=${e.ctrlKey} meta=${e.metaKey ?? false} prevented=${e.defaultPrevented}`;
}

export function describePointer(e: {
  pointerId: number;
  pointerType: string;
  clientX: number;
  clientY: number;
  isPrimary: boolean;
}): string {
  return `id=${e.pointerId} ${e.pointerType} primary=${e.isPrimary} at ${Math.round(e.clientX)},${Math.round(e.clientY)}`;
}

export function describeTouch(e: {
  touches: { length: number };
  changedTouches: { length: number };
}): string {
  return `touches=${e.touches.length} changed=${e.changedTouches.length}`;
}

export function describeGesture(e: { scale?: number; rotation?: number }): string {
  return `scale=${round(e.scale ?? 0)} rotation=${round(e.rotation ?? 0)}`;
}

/** Fixed-size log that drops the oldest entries and counts every event type it ever saw. */
export function createEventLog(capacity: number) {
  const events: DiagEvent[] = [];
  const counts = new Map<string, number>();
  return {
    push(e: DiagEvent): void {
      counts.set(e.type, (counts.get(e.type) ?? 0) + 1);
      events.push(e);
      if (events.length > capacity) events.shift();
    },
    clear(): void {
      events.length = 0;
      counts.clear();
    },
    get events(): readonly DiagEvent[] {
      return events;
    },
    get counts(): ReadonlyMap<string, number> {
      return counts;
    },
  };
}

export type DiagLog = ReturnType<typeof createEventLog>;

/** Everything the report shows besides the event log. */
export type DiagSnapshot = {
  canvasZoom: number;
  page: {
    dpr: number;
    innerWidth: number;
    innerHeight: number;
    visualScale: number | null;
    userAgent: string;
  };
  webview: Record<string, unknown> | { error: string } | null;
};

/** Plain-text report the owner can paste into a chat. */
export function buildReport(snap: DiagSnapshot, log: DiagLog, tail = 60): string {
  const lines: string[] = [];
  lines.push('ArchaDev gesture diagnostics');
  lines.push(`canvas zoom: ${round(snap.canvasZoom * 100)}%`);
  const p = snap.page;
  lines.push(
    `page: ${p.innerWidth}x${p.innerHeight} dpr=${p.dpr} visualViewport.scale=${p.visualScale ?? 'n/a'} (must stay 1)`,
  );
  lines.push(`ua: ${p.userAgent}`);
  lines.push('webview settings:');
  if (!snap.webview) lines.push('  (not available)');
  else for (const [k, v] of Object.entries(snap.webview)) lines.push(`  ${k}: ${fmtValue(v)}`);
  lines.push('event counts:');
  const counts = [...log.counts.entries()].sort(([a], [b]) => a.localeCompare(b));
  if (counts.length === 0) lines.push('  (no events yet)');
  for (const [type, n] of counts) lines.push(`  ${type}: ${n}`);
  const tailEvents = log.events.slice(-tail);
  lines.push(`last ${tailEvents.length} events:`);
  for (const e of tailEvents) lines.push(`  +${Math.round(e.at)}ms ${e.type} ${e.detail}`);
  return lines.join('\n');
}

const WHEEL = ['wheel'];
const POINTER = ['pointerdown', 'pointermove', 'pointerup', 'pointercancel'];
const TOUCH = ['touchstart', 'touchmove', 'touchend', 'touchcancel'];
const GESTURE = ['gesturestart', 'gesturechange', 'gestureend'];

/**
 * Starts recording input events on `target` and returns a function that stops it. Listeners are passive and run in the
 * bubble phase so `defaultPrevented` shows whether the canvas or the zoom guard claimed the event. Nothing is attached
 * while diagnostics are closed.
 */
export function attachRecorder(
  target: Window,
  log: DiagLog,
  onEvent: () => void,
  now: () => number = () => performance.now(),
): () => void {
  const t0 = now();
  const add = (kind: DiagEvent['kind'], types: string[], describe: (e: never) => string) => {
    const handler = (e: Event) => {
      // Pointer moves are very frequent; keep only touch/pen moves so a mouse hover does not flood the log.
      if (e.type === 'pointermove' && (e as PointerEvent).pointerType === 'mouse') return;
      log.push({ at: now() - t0, kind, type: e.type, detail: describe(e as never) });
      onEvent();
    };
    for (const type of types) target.addEventListener(type, handler, { passive: true });
    return () => {
      for (const type of types) target.removeEventListener(type, handler);
    };
  };
  const stops = [
    add('wheel', WHEEL, describeWheel),
    add('pointer', POINTER, describePointer),
    add('touch', TOUCH, describeTouch),
    add('gesture', GESTURE, describeGesture),
  ];
  return () => {
    for (const stop of stops) stop();
  };
}
