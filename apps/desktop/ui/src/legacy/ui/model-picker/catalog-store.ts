import type { ModelCatalog } from '@archa/protocol';

/*
 * Per-agent model catalogs for the picker, outside React so the fetch rules are testable and cannot be
 * triggered by re-renders: an agent is fetched once, again only on an explicit refresh or when the last
 * answer is older than the caller's `maxAgeMs`, and never twice at the same time.
 */

export type Slot =
  | { status: 'loading' }
  | { status: 'ready'; catalog: ModelCatalog; at: number; refreshing?: boolean }
  | { status: 'error'; message: string };

export type CatalogLoader = (agent: string, refresh: boolean) => Promise<ModelCatalog>;

export type CatalogStore = {
  /** Fetches `agent` unless a fresh enough answer exists or a fetch is already running. */
  ensure(agent: string, opts?: { refresh?: boolean; maxAgeMs?: number }): void;
  /** Swaps the loader (its identity may change every render); never triggers a fetch. */
  setLoader(load: CatalogLoader): void;
  getSnapshot(): Record<string, Slot>;
  subscribe(listener: () => void): () => void;
};

export function createCatalogStore(initial: CatalogLoader, now: () => number = Date.now): CatalogStore {
  let load = initial;
  let slots: Record<string, Slot> = {};
  const inflight = new Set<string>();
  const listeners = new Set<() => void>();
  const set = (agent: string, slot: Slot) => {
    slots = { ...slots, [agent]: slot };
    for (const l of listeners) l();
  };
  return {
    ensure(agent, opts = {}) {
      const cur = slots[agent];
      if (inflight.has(agent)) return;
      if (cur?.status === 'ready' && !opts.refresh && now() - cur.at < (opts.maxAgeMs ?? Number.POSITIVE_INFINITY)) return;
      inflight.add(agent);
      // Keep showing the previous list while it is being refreshed.
      set(agent, cur?.status === 'ready' ? { ...cur, refreshing: true } : { status: 'loading' });
      load(agent, opts.refresh === true).then(
        (catalog) => {
          inflight.delete(agent);
          set(agent, { status: 'ready', catalog, at: now() });
        },
        (e: unknown) => {
          inflight.delete(agent);
          if (cur?.status === 'ready') set(agent, { status: 'ready', catalog: cur.catalog, at: cur.at });
          else set(agent, { status: 'error', message: e instanceof Error ? e.message : String(e) });
        },
      );
    },
    setLoader(next) {
      load = next;
    },
    getSnapshot: () => slots,
    subscribe(l) {
      listeners.add(l);
      return () => {
        listeners.delete(l);
      };
    },
  };
}
