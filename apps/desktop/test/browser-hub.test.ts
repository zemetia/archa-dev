import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { describe, expect, it, vi } from 'vitest';
import type { BrowserCommand, Channel, Message } from '@archa/protocol';

/* One browser per window (blueprint BROWSER → Sessions): routing, isolation, release. */

vi.mock('electron', () => ({ nativeImage: {}, WebContentsView: class {} }));
const { BrowserHub, windowForProject, emptyBrowserState } = await import('../src/main/browser-hub');
const { newHost } = await import('./host-helper');

type Win = { name: string };
class FakeBrowser {
  disposed = false;
  tabs: string[] = [];
  constructor(public win: Win) {}
  dispose() { this.disposed = true; this.tabs = []; }
}

describe('windowForProject', () => {
  const a = { name: 'A' }, b = { name: 'B' }, pub = { name: 'public' }, pub2 = { name: 'public2' };
  const wins = [{ win: a, project: 'D:\\work\\site-a' }, { win: b, project: 'D:/work/site-b' }, { win: pub, project: null }, { win: pub2, project: null }];

  it('sends a project document to the window of that project, whatever window has focus', () => {
    expect(windowForProject('D:/work/site-b', wins, a)).toBe(b);
    expect(windowForProject('d:\\work\\SITE-A\\', wins, b)).toBe(a);
  });
  it('sends a public document to a public window, preferring the focused one', () => {
    expect(windowForProject(null, wins, a)).toBe(pub);
    expect(windowForProject(null, wins, pub2)).toBe(pub2);
  });
  it('never falls back to another project\'s window', () => {
    expect(windowForProject('D:/work/site-c', wins, a)).toBeUndefined();
    expect(windowForProject(null, [{ win: a, project: 'D:/work/site-a' }], a)).toBeUndefined();
  });
});

describe('BrowserHub', () => {
  it('gives each window its own browser and tabs', () => {
    const hub = new BrowserHub<Win, FakeBrowser>((w) => new FakeBrowser(w));
    const a = { name: 'A' }, b = { name: 'B' };
    hub.manager(a).tabs.push('t1');
    expect(hub.manager(a)).toBe(hub.manager(a));
    expect(hub.manager(b)).not.toBe(hub.manager(a));
    expect(hub.manager(b).tabs).toEqual([]);
    expect(hub.existing({ name: 'C' })).toBeUndefined();
  });
  it('closes only the closed window\'s tabs', () => {
    const hub = new BrowserHub<Win, FakeBrowser>((w) => new FakeBrowser(w));
    const a = { name: 'A' }, b = { name: 'B' };
    const ma = hub.manager(a), mb = hub.manager(b);
    mb.tabs.push('t1');
    hub.release(a);
    expect(ma.disposed).toBe(true);
    expect(mb.disposed).toBe(false);
    expect(mb.tabs).toEqual(['t1']);
    expect(hub.existing(a)).toBeUndefined();
    hub.releaseAll();
    expect(mb.disposed).toBe(true);
  });
  it('an empty state is a fresh object', () => {
    expect(emptyBrowserState()).toEqual({ tabs: [], activeId: null, agent: null, emulated: null });
    expect(emptyBrowserState()).not.toBe(emptyBrowserState());
  });
});

describe('agent.browser routing in the host', () => {
  it('tells the bridge which project the agent\'s document belongs to', async () => {
    const seen: Array<{ cmd: BrowserCommand; project: string | null }> = [];
    const ws = newHost({ browser: async (cmd: BrowserCommand, _agent: string, project: string | null) => { seen.push({ cmd, project }); return { text: 'ok' }; } });
    ws.attach({ send: (_m: Message) => {}, onMessage: () => {} } as Channel, { kind: 'renderer', name: 'window' });
    const agent = ws.attach({ send: () => {}, onMessage: () => {} }, { kind: 'mcp', name: 'claude', agentId: 'claude' });
    const dirA = join(tmpdir(), 'archa-site-a'), dirB = join(tmpdir(), 'archa-site-b');
    const inA = ws.ctx.newDoc('A doc', dirA);
    const inB = ws.ctx.newDoc('B doc', dirB);
    const pub = ws.ctx.newDoc('Loose');
    await ws.handlers['agent.browser']({ action: 'open', url: 'localhost:3000', docId: inB }, agent);
    await ws.handlers['agent.browser']({ action: 'open', url: 'localhost:3000', docId: inA }, agent);
    await ws.handlers['agent.browser']({ action: 'tabs', op: 'list', docId: pub }, agent);
    // The host normalises the folder for the platform; the hub compares slash- and case-insensitively.
    const norm = (p: string | null) => p?.replace(/\\/g, '/').toLowerCase() ?? null;
    expect(seen.map((x) => norm(x.project))).toEqual([norm(dirB), norm(dirA), null]);
    expect(seen[0]!.cmd).not.toHaveProperty('docId');
  });
});
