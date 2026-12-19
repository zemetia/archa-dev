import { windowBlockersReplySchema, type WindowBlockers } from '@archa/protocol';

/*
 * Restart gate across windows (blueprint APP_UI/06): every open window is asked what it would lose;
 * the answers are merged. A window that does not answer in time (hung / loading) counts as blocked (`unresponsive`).
 */

export type ProbeTarget = { title: string; ask: () => Promise<unknown> };

export async function probeWindows(targets: ProbeTarget[], timeoutMs = 1500): Promise<WindowBlockers[]> {
  const seen = new Map<string, number>();
  const named = targets.map((t) => {
    const n = (seen.get(t.title) ?? 0) + 1;
    seen.set(t.title, n);
    return { ...t, n };
  });
  const out = await Promise.all(named.map(async (t): Promise<WindowBlockers | null> => {
    const reply = await Promise.race([
      t.ask().catch(() => null),
      new Promise<null>((r) => setTimeout(() => r(null), timeoutMs)),
    ]);
    const dupes = (seen.get(t.title) ?? 0) > 1;
    const window = dupes ? `${t.title} (${t.n})` : t.title;
    const parsed = windowBlockersReplySchema.safeParse(reply);
    // No usable answer = the window may be hung with unsaved work: it blocks, it never counts as clear.
    if (!parsed.success) return { window, unsaved: [], running: 0, unresponsive: true };
    if (!parsed.data.unsaved.length && !parsed.data.running) return null;
    return { window, ...parsed.data };
  }));
  return out.filter((x): x is WindowBlockers => x !== null);
}
