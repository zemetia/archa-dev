import type { ModelCatalog } from '@archa/protocol';
import { describe, expect, it, vi } from 'vitest';
import { createCatalogStore } from './catalog-store';

const cat = (agent: string): ModelCatalog => ({ agent, installed: true, source: 'cli', models: [] });
const tick = () => new Promise((r) => setTimeout(r, 0));

describe('createCatalogStore', () => {
  it('fetches an agent once however often it is asked (re-renders)', async () => {
    const load = vi.fn(async (a: string) => cat(a));
    const s = createCatalogStore(load);
    for (let i = 0; i < 20; i++) s.ensure('claude');
    await tick();
    for (let i = 0; i < 20; i++) s.ensure('claude');
    expect(load).toHaveBeenCalledTimes(1);
    expect(s.getSnapshot().claude?.status).toBe('ready');
  });

  it('a new loader identity does not cause a fetch', async () => {
    const first = vi.fn(async (a: string) => cat(a));
    const s = createCatalogStore(first);
    s.ensure('claude');
    await tick();
    const second = vi.fn(async (a: string) => cat(a));
    s.setLoader(second);
    s.ensure('claude');
    expect(first).toHaveBeenCalledTimes(1);
    expect(second).not.toHaveBeenCalled();
  });

  it('refetches on explicit refresh or when the answer is older than maxAgeMs, and passes refresh through', async () => {
    let t = 1000;
    const load = vi.fn(async (a: string, _refresh: boolean) => cat(a));
    const s = createCatalogStore(load, () => t);
    s.ensure('agy');
    await tick();
    t += 30_000;
    s.ensure('agy', { maxAgeMs: 60_000 });
    expect(load).toHaveBeenCalledTimes(1);
    t += 40_000;
    s.ensure('agy', { maxAgeMs: 60_000 });
    await tick();
    expect(load).toHaveBeenCalledTimes(2);
    s.ensure('agy', { refresh: true });
    await tick();
    expect(load).toHaveBeenLastCalledWith('agy', true);
  });

  it('shares one in-flight fetch and keeps the old list when a refresh fails', async () => {
    let fail = false;
    const load = vi.fn(async (a: string) => { if (fail) throw new Error('boom'); return cat(a); });
    const s = createCatalogStore(load);
    s.ensure('claude');
    s.ensure('claude');
    expect(load).toHaveBeenCalledTimes(1);
    await tick();
    fail = true;
    s.ensure('claude', { refresh: true });
    await tick();
    expect(s.getSnapshot().claude?.status).toBe('ready');
    const e = createCatalogStore(async () => { throw new Error('nope'); });
    e.ensure('x');
    await tick();
    expect(e.getSnapshot().x).toEqual({ status: 'error', message: 'nope' });
  });

  it('notifies subscribers', async () => {
    const s = createCatalogStore(async (a) => cat(a));
    const l = vi.fn();
    const off = s.subscribe(l);
    s.ensure('claude');
    await tick();
    expect(l).toHaveBeenCalledTimes(2);
    off();
    s.ensure('agy');
    expect(l).toHaveBeenCalledTimes(2);
  });
});
