import type { BrowserState } from '@archa/protocol';

/*
 * One browser per app window (blueprint BROWSER → Sessions). The hub owns the windows' browsers and
 * decides which window an agent call belongs to. No Electron import: the window type and the browser
 * are injected, so the routing is unit-tested without an app.
 */

export const emptyBrowserState = (): BrowserState => ({ tabs: [], activeId: null, agent: null, emulated: null });

type Disposable = { dispose(): void };

export class BrowserHub<W extends object, M extends Disposable> {
  private byWindow = new Map<W, M>();
  constructor(private make: (win: W) => M) {}

  /** The window's browser, created on first use. */
  manager(win: W): M {
    let m = this.byWindow.get(win);
    if (!m) { m = this.make(win); this.byWindow.set(win, m); }
    return m;
  }

  /** The window's browser if it has one (nothing to create just to say "empty"). */
  existing(win: W): M | undefined {
    return this.byWindow.get(win);
  }

  /** The window closed: its tabs close with it. */
  release(win: W) {
    this.byWindow.get(win)?.dispose();
    this.byWindow.delete(win);
  }

  releaseAll() {
    for (const win of [...this.byWindow.keys()]) this.release(win);
  }
}

const trimmed = (p: string) => p.replace(/[\\/]+$/, '').replace(/\\/g, '/').toLowerCase();
const same = (a: string, b: string) => trimmed(a) === trimmed(b);

/**
 * The window that owns a document's project context (a project folder, or null = the public window).
 * Never falls back to another project's window: no match = undefined, and the agent is told so.
 * Several windows on the same context (only the public one can) → the focused one, else the first.
 */
export function windowForProject<W>(project: string | null, windows: ReadonlyArray<{ win: W; project: string | null }>, focused?: W | null): W | undefined {
  const own = windows.filter((w) => (project === null ? w.project === null : w.project !== null && same(w.project, project)));
  return (own.find((w) => w.win === focused) ?? own[0])?.win;
}
