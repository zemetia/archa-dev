import type { UpdateState } from '@archa/protocol';

/*
 * Auto-update state machine (blueprint APP_UI/ updates doc). Pure: it takes the `electron-updater`
 * autoUpdater as `updater`, so tests drive it with a fake. Background checks are quiet — failures
 * (offline, rate limit) go to the log and change nothing; only a manual check shows an error.
 */

export const FIRST_CHECK_MS = 30_000;
export const CHECK_EVERY_MS = 4 * 60 * 60 * 1000;

type Info = { version: string; releaseNotes?: string | Array<{ version?: string; note?: string | null }> | null };

/** The slice of electron-updater's AppUpdater this module uses. */
export interface UpdaterLike {
  autoDownload: boolean;
  autoInstallOnAppQuit: boolean;
  allowPrerelease: boolean;
  logger: unknown;
  on(event: 'checking-for-update' | 'update-not-available', cb: () => void): unknown;
  on(event: 'update-available' | 'update-downloaded', cb: (info: Info) => void): unknown;
  on(event: 'download-progress', cb: (p: { percent: number }) => void): unknown;
  on(event: 'error', cb: (e: Error) => void): unknown;
  checkForUpdates(): Promise<unknown>;
  quitAndInstall(isSilent?: boolean, isForceRunAfter?: boolean): void;
}

export type UpdaterOptions = {
  updater: UpdaterLike;
  currentVersion: string;
  /** Why updates are off (dev build, opt-out); undefined when they are on. */
  disabledReason?: string;
  log: (message: string) => void;
  /** Called once per downloaded version (OS notification). */
  onReady?: (version: string) => void;
  now?: () => number;
};

export type Updater = {
  state(): UpdateState;
  subscribe(cb: (s: UpdateState) => void): () => void;
  /** Schedules the launch check and the periodic checks. */
  start(): void;
  stop(): void;
  check(manual: boolean): Promise<void>;
  /** Quits and installs the downloaded update (only when ready). */
  install(): boolean;
};

export function createUpdater(opts: UpdaterOptions): Updater {
  const { updater, currentVersion, log } = opts;
  const now = opts.now ?? Date.now;
  const listeners = new Set<(s: UpdateState) => void>();
  let state: UpdateState = opts.disabledReason
    ? { status: 'disabled', currentVersion, reason: opts.disabledReason }
    : { status: 'idle', currentVersion };
  let manual = false;
  let announced: string | null = null;
  let timers: Array<ReturnType<typeof setTimeout>> = [];

  const set = (next: Partial<UpdateState> & Pick<UpdateState, 'status'>) => {
    const keep = next.status === 'downloading' || next.status === 'ready';
    const { version, notes, percent, error, reason, ...base } = state;
    void error; void reason;
    state = { ...base, ...(keep ? { version, notes, percent } : {}), ...next };
    for (const cb of listeners) cb(state);
  };
  const busy = () => state.status === 'checking' || state.status === 'downloading' || state.status === 'ready';

  if (!opts.disabledReason) {
    updater.autoDownload = true;
    updater.autoInstallOnAppQuit = true; // "Later" = install when the app quits.
    updater.allowPrerelease = false;
    updater.on('checking-for-update', () => { if (state.status !== 'downloading' && state.status !== 'ready') set({ status: 'checking' }); });
    updater.on('update-available', (info) => set({ status: 'downloading', version: info.version, notes: notesToText(info.releaseNotes), percent: 0, checkedAt: now() }));
    updater.on('update-not-available', () => { manual = false; set({ status: 'up-to-date', checkedAt: now() }); });
    updater.on('download-progress', (p) => set({ status: 'downloading', percent: Math.max(0, Math.min(100, Math.round(p.percent))) }));
    updater.on('update-downloaded', (info) => {
      manual = false;
      set({ status: 'ready', version: info.version, notes: info.releaseNotes !== undefined ? notesToText(info.releaseNotes) : state.notes, percent: 100, checkedAt: now() });
      if (announced !== info.version) { announced = info.version; opts.onReady?.(info.version); }
    });
    updater.on('error', (e) => {
      log(`update error: ${e?.message ?? String(e)}`);
      const wasManual = manual;
      manual = false;
      // A background failure leaves the state as it was (a finished download stays ready).
      if (state.status === 'ready') return;
      if (wasManual) set({ status: 'error', error: friendly(e), checkedAt: now() });
      else set({ status: 'idle' });
    });
  }

  async function check(isManual: boolean) {
    if (state.status === 'disabled' || busy()) return;
    manual = isManual;
    if (isManual) set({ status: 'checking' });
    try {
      await updater.checkForUpdates();
    } catch (e) {
      // electron-updater also emits `error`; this catches a throw before it got that far.
      if (state.status === 'checking') {
        log(`update check failed: ${(e as Error)?.message ?? String(e)}`);
        const wasManual = manual;
        manual = false;
        if (wasManual) set({ status: 'error', error: friendly(e as Error), checkedAt: now() });
        else set({ status: 'idle' });
      }
    }
  }

  return {
    state: () => state,
    subscribe(cb) { listeners.add(cb); return () => { listeners.delete(cb); }; },
    start() {
      if (state.status === 'disabled' || timers.length) return;
      timers.push(setTimeout(() => void check(false), FIRST_CHECK_MS));
      const every = setInterval(() => void check(false), CHECK_EVERY_MS);
      timers.push(every as unknown as ReturnType<typeof setTimeout>);
    },
    stop() {
      for (const t of timers) { clearTimeout(t); clearInterval(t as unknown as ReturnType<typeof setInterval>); }
      timers = [];
    },
    check,
    install() {
      if (state.status !== 'ready') return false;
      updater.quitAndInstall(false, true);
      return true;
    },
  };
}

/** A short sentence for the About page; the raw error stays in the log. */
export function friendly(e: Error | undefined): string {
  const m = e?.message ?? '';
  if (/ENOTFOUND|ENETUNREACH|ECONNREFUSED|ETIMEDOUT|ECONNRESET|EAI_AGAIN|net::ERR_(INTERNET|NAME|CONNECTION)|offline/i.test(m)) return 'Could not reach GitHub. Check your internet connection.';
  if (/\b403\b|\b429\b|rate limit/i.test(m)) return 'GitHub is limiting requests right now. Try again in a few minutes.';
  if (/\b404\b|latest\.yml|Cannot find/i.test(m)) return 'No update information was found for the latest release.';
  return m.split('\n')[0]?.slice(0, 160) || 'Could not check for updates.';
}

/** GitHub release notes arrive as HTML (or a list of per-version notes); show them as plain Markdown-ish text. */
export function notesToText(notes: Info['releaseNotes']): string | undefined {
  if (!notes) return undefined;
  const html = typeof notes === 'string' ? notes : notes.map((n) => n.note ?? '').join('\n');
  const text = html
    .replace(/<h[1-6][^>]*>(.*?)<\/h[1-6]>/gis, (_m, t: string) => `\n### ${strip(t)}\n`)
    .replace(/<li[^>]*>/gi, '\n- ')
    .replace(/<\/(p|ul|ol|div)>/gi, '\n')
    .replace(/<br\s*\/?>/gi, '\n')
    .replace(/<strong[^>]*>(.*?)<\/strong>|<b[^>]*>(.*?)<\/b>/gis, (_m, a?: string, b?: string) => `**${strip(a ?? b ?? '')}**`)
    .replace(/<code[^>]*>(.*?)<\/code>/gis, (_m, t: string) => `\`${strip(t)}\``)
    .replace(/<[^>]+>/g, '')
    .replace(/&nbsp;/g, ' ').replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&quot;/g, '"').replace(/&#39;/g, "'").replace(/&amp;/g, '&')
    .replace(/\n{3,}/g, '\n\n')
    .trim();
  return text ? text.slice(0, 6000) : undefined;
}
const strip = (s: string) => s.replace(/<[^>]+>/g, '');
