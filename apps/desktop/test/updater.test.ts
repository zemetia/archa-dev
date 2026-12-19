import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { CHECK_EVERY_MS, createUpdater, FIRST_CHECK_MS, friendly, notesToText, type UpdaterLike } from '../src/main/updater';
import { probeWindows } from '../src/main/update-gate';
import { installBlockers, updateCardVisible } from '../src/renderer/lib/updates';

/** A fake electron-updater: tests emit its events the way the real one does. */
function fakeUpdater() {
  const handlers = new Map<string, (arg?: unknown) => void>();
  const u = {
    autoDownload: false, autoInstallOnAppQuit: false, allowPrerelease: true, logger: null,
    on: (event: string, cb: (arg?: unknown) => void) => { handlers.set(event, cb); return u; },
    checkForUpdates: vi.fn(async () => { emit('checking-for-update'); }),
    quitAndInstall: vi.fn(),
  };
  const emit = (event: string, arg?: unknown) => handlers.get(event)?.(arg);
  return { u: u as unknown as UpdaterLike & typeof u, emit };
}

function setup(over: { disabledReason?: string } = {}) {
  const f = fakeUpdater();
  const log = vi.fn();
  const onReady = vi.fn();
  const up = createUpdater({ updater: f.u, currentVersion: '1.9.1', log, onReady, now: () => 1000, ...over });
  const states: string[] = [];
  up.subscribe((s) => states.push(s.status));
  return { ...f, up, log, onReady, states };
}

describe('updater state machine', () => {
  beforeEach(() => { vi.useFakeTimers(); });
  afterEach(() => { vi.useRealTimers(); });

  it('configures electron-updater: background download, install on quit, no prereleases', () => {
    const { u } = setup();
    expect(u.autoDownload).toBe(true);
    expect(u.autoInstallOnAppQuit).toBe(true);
    expect(u.allowPrerelease).toBe(false);
  });

  it('is disabled in dev builds and never checks or schedules', async () => {
    const { up, u } = setup({ disabledReason: 'Updates are off in development builds.' });
    up.start();
    await vi.advanceTimersByTimeAsync(CHECK_EVERY_MS * 2);
    await up.check(true);
    expect(u.checkForUpdates).not.toHaveBeenCalled();
    expect(up.state()).toMatchObject({ status: 'disabled', reason: 'Updates are off in development builds.' });
  });

  it('checks once after a short delay on launch, then every few hours', async () => {
    const { up, u, emit } = setup();
    up.start();
    await vi.advanceTimersByTimeAsync(FIRST_CHECK_MS - 1);
    expect(u.checkForUpdates).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(u.checkForUpdates).toHaveBeenCalledTimes(1);
    emit('update-not-available');
    await vi.advanceTimersByTimeAsync(CHECK_EVERY_MS);
    expect(u.checkForUpdates).toHaveBeenCalledTimes(2);
    up.stop();
    await vi.advanceTimersByTimeAsync(CHECK_EVERY_MS * 3);
    expect(u.checkForUpdates).toHaveBeenCalledTimes(2);
  });

  it('goes checking → downloading (with percent) → ready and announces once', async () => {
    const { up, emit, onReady, states } = setup();
    await up.check(true);
    expect(up.state().status).toBe('checking');
    emit('update-available', { version: '1.10.0', releaseNotes: '<h3>Export</h3><ul><li>Faster PDFs</li></ul>' });
    expect(up.state()).toMatchObject({ status: 'downloading', version: '1.10.0', percent: 0 });
    emit('download-progress', { percent: 41.6 });
    expect(up.state().percent).toBe(42);
    emit('update-downloaded', { version: '1.10.0' });
    expect(up.state()).toMatchObject({ status: 'ready', version: '1.10.0', percent: 100 });
    expect(up.state().notes).toContain('- Faster PDFs');
    expect(onReady).toHaveBeenCalledExactlyOnceWith('1.10.0');
    expect([...new Set(states)]).toEqual(['checking', 'downloading', 'ready']);
  });

  it('reports up to date with the check time', async () => {
    const { up, emit } = setup();
    await up.check(true);
    emit('update-not-available');
    expect(up.state()).toMatchObject({ status: 'up-to-date', checkedAt: 1000 });
  });

  it('keeps background failures quiet: logged, no error state', async () => {
    const { up, emit, log } = setup();
    await up.check(false);
    emit('error', new Error('getaddrinfo ENOTFOUND github.com'));
    expect(log).toHaveBeenCalledWith(expect.stringContaining('ENOTFOUND'));
    expect(up.state().status).toBe('idle');
    expect(up.state().error).toBeUndefined();
  });

  it('shows a failure only for a manual check, then recovers on the next check', async () => {
    const { up, emit } = setup();
    await up.check(true);
    emit('error', new Error('HttpError: 403 rate limit exceeded'));
    expect(up.state()).toMatchObject({ status: 'error', error: 'GitHub is limiting requests right now. Try again in a few minutes.' });
    await up.check(true);
    expect(up.state().status).toBe('checking');
    expect(up.state().error).toBeUndefined();
  });

  it('reports a manual check that throws before electron-updater emitted anything', async () => {
    const { up, u } = setup();
    u.checkForUpdates.mockRejectedValueOnce(new Error('ECONNREFUSED'));
    await up.check(true);
    expect(up.state()).toMatchObject({ status: 'error', error: 'Could not reach GitHub. Check your internet connection.' });
  });

  it('does not start a second check while one runs, downloads or waits for a restart', async () => {
    const { up, u, emit } = setup();
    await up.check(true);
    await up.check(true);
    expect(u.checkForUpdates).toHaveBeenCalledTimes(1);
    emit('update-available', { version: '1.10.0' });
    await up.check(false);
    emit('update-downloaded', { version: '1.10.0' });
    await up.check(true);
    expect(u.checkForUpdates).toHaveBeenCalledTimes(1);
  });

  it('a failed background check never drops a finished download', async () => {
    const { up, emit } = setup();
    await up.check(false);
    emit('update-available', { version: '1.10.0' });
    emit('update-downloaded', { version: '1.10.0' });
    emit('error', new Error('boom'));
    expect(up.state()).toMatchObject({ status: 'ready', version: '1.10.0' });
  });

  it('installs only when ready', async () => {
    const { up, u, emit } = setup();
    expect(up.install()).toBe(false);
    await up.check(true);
    emit('update-available', { version: '1.10.0' });
    expect(up.install()).toBe(false);
    emit('update-downloaded', { version: '1.10.0' });
    expect(up.install()).toBe(true);
    expect(u.quitAndInstall).toHaveBeenCalledWith(false, true);
  });
});

describe('helpers', () => {
  it('turns GitHub release HTML into readable text', () => {
    expect(notesToText('<h3>Agents</h3><ul><li><strong>Web</strong> reads <code>capture</code> &amp; more</li></ul>')).toBe('### Agents\n\n- **Web** reads `capture` & more');
    expect(notesToText(null)).toBeUndefined();
    expect(notesToText([{ version: '1.10.0', note: '<p>Hi</p>' }])).toBe('Hi');
  });

  it('words common failures plainly', () => {
    expect(friendly(new Error('net::ERR_INTERNET_DISCONNECTED'))).toMatch(/internet/);
    expect(friendly(new Error('Cannot find latest.yml in the latest release artifacts'))).toMatch(/No update information/);
    expect(friendly(undefined)).toBe('Could not check for updates.');
  });
});

describe('restart gate (renderer)', () => {
  const doc = (id: string, dirty: boolean) => ({ id, name: id, dirty });
  it('lists unsaved documents and counts running agents', () => {
    const b = installBlockers([doc('a', true), doc('b', false)], { r1: { status: 'running' }, r2: { status: 'done' } });
    expect(b.unsaved.map((d) => d.id)).toEqual(['a']);
    expect(b.running).toBe(1);
    expect(installBlockers([doc('a', false)], {})).toEqual({ unsaved: [], running: 0 });
  });

  it('shows the card while downloading or ready, until dismissed for that stage', () => {
    const base = { ask: null, blocked: [], waiting: false } as const;
    const ready = { status: 'ready', currentVersion: '1.9.1', version: '1.10.0' } as const;
    expect(updateCardVisible({ ...base, state: { ...ready, status: 'downloading' }, hidden: null })).toBe(true);
    expect(updateCardVisible({ ...base, state: ready, hidden: null })).toBe(true);
    expect(updateCardVisible({ ...base, state: ready, hidden: '1.10.0:ready' })).toBe(false);
    expect(updateCardVisible({ ...base, state: { ...ready, status: 'up-to-date' }, hidden: null })).toBe(false);
    expect(updateCardVisible({ ...base, state: null, hidden: null })).toBe(false);
  });
});

describe('restart gate across windows (main)', () => {
  const win = (title: string, reply: unknown) => ({ title, ask: async () => reply });

  it('names every window that has unsaved documents or a running agent', async () => {
    const blocked = await probeWindows([
      win('Site — ArchaDev', { unsaved: ['Home'], running: 0 }),
      win('Docs — ArchaDev', { unsaved: [], running: 2 }),
      win('Clean — ArchaDev', { unsaved: [], running: 0 }),
    ]);
    expect(blocked).toEqual([
      { window: 'Site — ArchaDev', unsaved: ['Home'], running: 0 },
      { window: 'Docs — ArchaDev', unsaved: [], running: 2 },
    ]);
  });

  it('numbers windows that share a title', async () => {
    const blocked = await probeWindows([
      win('ArchaDev', { unsaved: ['A'], running: 0 }),
      win('ArchaDev', { unsaved: ['B'], running: 0 }),
    ]);
    expect(blocked.map((b) => b.window)).toEqual(['ArchaDev (1)', 'ArchaDev (2)']);
  });

  it('treats a bad answer or a throw as not responding, never as clear', async () => {
    const blocked = await probeWindows([
      win('Garbled', 'garbage'),
      { title: 'Gone', ask: async () => { throw new Error('gone'); } },
    ]);
    expect(blocked).toEqual([
      { window: 'Garbled', unsaved: [], running: 0, unresponsive: true },
      { window: 'Gone', unsaved: [], running: 0, unresponsive: true },
    ]);
  });

  it('blocks on a window that never answers within the limit, by its title', async () => {
    vi.useFakeTimers();
    const p = probeWindows([{ title: 'Hung — ArchaDev', ask: () => new Promise(() => {}) }, win('Busy', { unsaved: [], running: 1 }), win('Clean', { unsaved: [], running: 0 })], 1500);
    await vi.advanceTimersByTimeAsync(1500);
    expect(await p).toEqual([
      { window: 'Hung — ArchaDev', unsaved: [], running: 0, unresponsive: true },
      { window: 'Busy', unsaved: [], running: 1 },
    ]);
    vi.useRealTimers();
  });
});
