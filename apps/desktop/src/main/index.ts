import { basename, dirname, isAbsolute, join, normalize, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { appendFileSync, existsSync, statSync } from 'node:fs';
import { app, BrowserWindow, dialog, ipcMain, MessageChannelMain, Notification, shell, utilityProcess, type UtilityProcess } from 'electron';
import { autoUpdater } from 'electron-updater';
import { z } from 'zod';
import { browserCommandSchema, captureRequestSchema, formatBytes, websiteJobSchema, pdfSettingsSchema, type MainBridgeResponse } from '@archa/protocol';
import { BrowserManager, flushBrowserSession } from './browser';
import { BrowserHub, emptyBrowserState, windowForProject } from './browser-hub';
import { capturePage } from './capture';
import { exportWebsite, WebsiteCancelled } from './website';
import { paths } from '@archa/protocol/node';
import { captureKey } from '@archa/protocol';
import { exportPdf, PdfCancelled } from './pdf';
import { embedShotArgs, saveEmbedShot } from './embed-shot';
import { segment, segmentArgs, stopMlHost } from './models';
import { handleAssetProtocol, registerAssetScheme } from './assets-protocol';
import { createUpdater } from './updater';
import { probeWindows } from './update-gate';

registerAssetScheme();

/* Main process: windows, argv, dialogs, core host lifecycle. Holds no document state (blueprint ARCHITECTURE/01). */

type OpenIntent = { kind: 'file'; path: string } | { kind: 'project'; path: string } | { kind: 'none' };

/**
 * Chromium moves its own switches (`--allow-file-access-from-files`, …) in front of positional arguments in a
 * second instance's argv, so `--project <dir>` can arrive as `--project --some-switch <dir>`: a flag without a
 * value takes the first positional argument instead. The app path (dev) and `.` are not positional.
 */
/** Native OS notification (export finished / failed); clicking runs `onClick`. Silent where unsupported. */
function notify(title: string, body: string, onClick: () => void) {
  if (!Notification.isSupported()) return;
  const n = new Notification({ title, body });
  n.on('click', onClick);
  n.show();
}

/** Auto-update (blueprint APP_UI/ updates doc): GitHub Releases feed, quiet background checks, off in dev builds. */
const updateLog = () => join(app.getPath('logs'), 'updater.log');
const updater = createUpdater({
  updater: autoUpdater,
  currentVersion: app.getVersion(),
  disabledReason: !app.isPackaged ? 'Updates are off in development builds.' : process.env.ARCHA_DISABLE_UPDATES === '1' ? 'Updates are turned off by ARCHA_DISABLE_UPDATES.' : undefined,
  log: (message) => {
    console.warn(`[updater] ${message}`);
    try { appendFileSync(updateLog(), `${new Date().toISOString()} ${message}
`); } catch { /* the log is best effort */ }
  },
  onReady: (version) => notify(`ArchaDev ${version} is ready`, 'Restart to update. It also installs when you quit.', () => {
    const win = BrowserWindow.getFocusedWindow() ?? [...windows][0];
    if (win) { if (win.isMinimized()) win.restore(); win.focus(); }
  }),
});
/** Asks every open window what a restart would lose (unsaved documents, running agents). */
let probeSeq = 0;
function probeAll() {
  return probeWindows([...windows].filter((w) => !w.isDestroyed()).map((w) => ({
    title: w.getTitle(),
    ask: () => new Promise<unknown>((resolve) => {
      const id = ++probeSeq;
      const onReply = (_e: unknown, replyId: unknown, data: unknown) => { if (replyId === id) { ipcMain.off('update:probe-reply', onReply); resolve(data); } };
      ipcMain.on('update:probe-reply', onReply);
      w.webContents.send('update:probe', id);
    }),
  })));
}
updater.subscribe((s) => { for (const w of windows) if (!w.isDestroyed()) w.webContents.send('update:state', s); });

function parseArgv(argv: string[], cwd: string): OpenIntent {
  const args = argv.slice(1);
  const appPath = normalize(app.getAppPath()).toLowerCase();
  const positional = args.filter((a) => !a.startsWith('-') && a !== '.' && normalize(resolve(cwd, a)).toLowerCase() !== appPath);
  const flag = (name: string) => {
    const eq = args.find((a) => a.startsWith(`${name}=`));
    if (eq) return eq.slice(name.length + 1);
    const i = args.indexOf(name);
    if (i < 0) return undefined;
    const next = args[i + 1];
    return next && !next.startsWith('-') ? next : positional[0];
  };
  const isDir = (p: string) => existsSync(p) && statSync(p).isDirectory();
  const file = flag('--file');
  if (file) return { kind: 'file', path: resolve(cwd, file) };
  const project = flag('--project');
  if (project && isDir(resolve(cwd, project))) return { kind: 'project', path: projectRoot(resolve(cwd, project)) };
  const bare = positional[0];
  if (bare && existsSync(resolve(cwd, bare))) {
    const p = resolve(cwd, bare);
    return isDir(p) ? { kind: 'project', path: projectRoot(p) } : { kind: 'file', path: p };
  }
  return { kind: 'none' };
}

/** Explorer may pass `D:\work\site\` or the `.design` folder itself; both mean the project `D:\work\site`. */
function projectRoot(path: string): string {
  let p = path.replace(/[\\/]+$/, '') || path;
  if (/^[A-Za-z]:$/.test(p)) p += '\\';
  return basename(p).toLowerCase() === '.design' ? dirname(p) : p;
}
const sameFolder = (a: string, b: string) => normalize(a).toLowerCase() === normalize(b).toLowerCase();

let core: UtilityProcess | null = null;
let restarts = 0;
const windows = new Set<BrowserWindow>();
/** The folder each window works in (a project), or null for the public window (blueprint ENTRY_POINTS/01). */
const contexts = new Map<number, string | null>();
/** One in-app browser per window: an agent's call goes to the window of its document's project, nowhere else. */
const browsers = new BrowserHub<BrowserWindow, BrowserManager>((win) => new BrowserManager(win));

/* The core host relays agent `browser` calls here; pages live in this process (blueprint BROWSER). */
const bridgeRequest = z.object({ type: z.literal('browser'), id: z.number(), agent: z.string().max(200), project: z.string().max(4096).nullable(), cmd: browserCommandSchema });

const captureMessage = z.object({ type: z.literal('capture'), id: z.number(), req: captureRequestSchema });

function onCoreMessage(msg: unknown) {
  // `capture` (blueprint BROWSER/05): hidden windows of their own, never the browser pane.
  if ((msg as { type?: string })?.type === 'capture') {
    const parsed = captureMessage.safeParse(msg);
    const id = (msg as { id?: unknown }).id;
    if (!parsed.success) { if (typeof id === 'number') core?.postMessage({ type: 'capture-result', id, ok: false, error: 'Invalid capture request' } satisfies MainBridgeResponse); return; }
    const { req } = parsed.data;
    capturePage(req.url, { refresh: req.refresh }).then(
      (manifest) => core?.postMessage({ type: 'capture-result', id: parsed.data.id, ok: true, manifest, dir: paths.capture(captureKey(req.url)) } satisfies MainBridgeResponse),
      (e: unknown) => core?.postMessage({ type: 'capture-result', id: parsed.data.id, ok: false, error: (e as Error).message } satisfies MainBridgeResponse),
    );
    return;
  }
  if ((msg as { type?: string })?.type !== 'browser') return;
  const parsed = bridgeRequest.safeParse(msg);
  const reply = (r: MainBridgeResponse) => core?.postMessage(r);
  if (!parsed.success) {
    const id = (msg as { id?: unknown }).id;
    if (typeof id === 'number') reply({ type: 'browser-result', id, ok: false, error: `Invalid browser command: ${parsed.error.issues[0]?.path.join('.')} ${parsed.error.issues[0]?.message}` });
    return;
  }
  const { id, agent, cmd, project } = parsed.data;
  const win = windowForProject(project, [...windows].map((w) => ({ win: w, project: contexts.get(w.webContents.id) ?? null })), BrowserWindow.getFocusedWindow());
  if (!win) {
    reply({ type: 'browser-result', id, ok: false, error: project ? `No ArchaDev window is open for the project ${basename(project) || project}; open it, then retry.` : 'No ArchaDev window is open for this document.' });
    return;
  }
  browsers.manager(win).run(cmd, agent).then(
    (r) => reply({ type: 'browser-result', id, ok: true, reply: r }),
    (e: unknown) => reply({ type: 'browser-result', id, ok: false, error: (e as Error).message }),
  );
}

// ArchaDev keeps its own agent logins (~/.archadev/profiles). Drop the config dirs and session markers a parent
// tool (Orca, another agent's terminal) hands down, so the core host and every agent it spawns see the real host login.
const INHERITED_AGENT_ENV = /^(CLAUDE_CONFIG_DIR|CODEX_HOME|CLAUDECODE|CLAUDE_CODE_ENTRYPOINT|ORCA_.+)$/i;
const ownEnv = () => Object.fromEntries(Object.entries(process.env).filter(([k]) => !INHERITED_AGENT_ENV.test(k)));

function startCore() {
  // Packaged builds ship the CLI under resources/cli (electron-builder extraResources).
  // Built-in design skills ship under resources/skills (electron-builder extraResources); in dev they are the repo's skills/.
  const builtinSkills = app.isPackaged ? join(process.resourcesPath, 'skills') : resolve(app.getAppPath(), '..', '..', 'skills');
  const env = app.isPackaged
    ? { ...ownEnv(), ARCHA_CLI: join(process.resourcesPath, 'cli', 'archa.cjs'), ARCHA_BUILTIN_SKILLS: builtinSkills }
    : { ...ownEnv(), ARCHA_BUILTIN_SKILLS: process.env.ARCHA_BUILTIN_SKILLS ?? builtinSkills };
  core = utilityProcess.fork(join(__dirname, 'core-host.js'), [], { serviceName: 'ArchaDev Core', stdio: 'inherit', env });
  core.on('message', onCoreMessage);
  core.on('exit', (code) => {
    core = null;
    if (code !== 0 && !quitting && restarts < 3) {
      restarts++;
      setTimeout(() => {
        startCore();
        for (const w of windows) connectWindow(w);
      }, 500 * restarts);
    }
  });
}

function connectWindow(win: BrowserWindow) {
  if (!core) return;
  const { port1, port2 } = new MessageChannelMain();
  core.postMessage({ type: 'connect', windowId: win.id }, [port1]);
  win.webContents.postMessage('core-port', null, [port2]);
}

/**
 * Canvas web pages (embed nodes) load arbitrary sites: no preload, no Node, sandboxed, their own
 * persistent session, http(s) only. Popups open in the system browser instead of new windows.
 */
function guardWebviews(win: BrowserWindow) {
  win.webContents.on('will-attach-webview', (e, prefs, params) => {
    delete prefs.preload;
    prefs.nodeIntegration = false;
    prefs.nodeIntegrationInSubFrames = false;
    prefs.contextIsolation = true;
    prefs.sandbox = true;
    prefs.webSecurity = true;
    params.partition = 'persist:archa-embed';
    const src = params.src ?? '';
    if (!/^https?:\/\//i.test(src) && src !== 'about:blank') e.preventDefault();
  });
  win.webContents.on('did-attach-webview', (_e, guest) => {
    guest.setWindowOpenHandler(({ url }) => {
      if (/^https?:\/\//i.test(url)) void shell.openExternal(url);
      return { action: 'deny' };
    });
    guest.on('will-navigate', (ev, url) => { if (!/^https?:\/\//i.test(url)) ev.preventDefault(); });
  });
}

/** A project opens in its own window; an open one is focused. */
function openProject(path: string) {
  const root = projectRoot(path);
  const open = [...windows].find((w) => { const c = contexts.get(w.webContents.id); return c && sameFolder(c, root); });
  if (!open) return createWindow({ kind: 'none' }, root);
  if (open.isMinimized()) open.restore();
  open.focus();
  return open;
}

function createWindow(intent: OpenIntent = { kind: 'none' }, project: string | null = null) {
  const win = new BrowserWindow({
    width: 1600,
    height: 980,
    minWidth: 960,
    minHeight: 600,
    backgroundColor: '#0e0e10',
    titleBarStyle: 'hidden',
    titleBarOverlay: process.platform === 'darwin' ? true : { color: '#0e0e10', symbolColor: '#a1a1aa', height: 40 },
    title: project ? `${basename(project) || project} — ArchaDev` : 'ArchaDev',
    show: false,
    webPreferences: {
      preload: join(__dirname, '../preload/index.js'),
      contextIsolation: true,
      nodeIntegration: false,
      sandbox: true,
      // Web-page nodes on the canvas are <webview> guests; will-attach-webview below locks them down.
      webviewTag: true,
    },
  });
  guardWebviews(win);
  windows.add(win);
  const contentsId = win.webContents.id;
  contexts.set(contentsId, project);
  win.on('page-title-updated', (e) => e.preventDefault());
  win.on('closed', () => {
    windows.delete(win);
    contexts.delete(contentsId);
    browsers.release(win); // its tabs close with it
    void flushBrowserSession(); // sign-ins reach the disk
  });
  win.once('ready-to-show', () => win.show());
  // Every load (first load, reload, crash recovery) needs a fresh core port; the open intent is sent once.
  let pendingIntent = intent;
  win.webContents.on('did-finish-load', () => {
    connectWindow(win);
    if (pendingIntent.kind !== 'none') win.webContents.send('open-intent', pendingIntent);
    pendingIntent = { kind: 'none' };
  });
  // A dead renderer leaves a blank window; reload it (documents live in the core host).
  // At most once per 10 s so a renderer that dies on load cannot spin.
  let lastCrash = 0;
  win.webContents.on('render-process-gone', (_e, details) => {
    console.error(`Renderer gone (${details.reason}, exit ${details.exitCode})`);
    if (details.reason === 'clean-exit' || win.isDestroyed() || Date.now() - lastCrash < 10_000) return;
    lastCrash = Date.now();
    win.webContents.reload();
  });
  win.webContents.setWindowOpenHandler(({ url }) => {
    void shell.openExternal(url);
    return { action: 'deny' };
  });
  if (process.env.ELECTRON_RENDERER_URL) void win.loadURL(process.env.ELECTRON_RENDERER_URL);
  else void win.loadFile(join(__dirname, '../renderer/index.html'));
  return win;
}

let quitting = false;

if (!app.requestSingleInstanceLock()) {
  app.quit();
} else {
  app.on('second-instance', (_e, argv, cwd) => {
    const intent = parseArgv(argv, cwd);
    if (intent.kind === 'project') { openProject(intent.path); return; }
    const win = BrowserWindow.getFocusedWindow() ?? [...windows][0];
    if (win && intent.kind !== 'none') {
      win.webContents.send('open-intent', intent);
      if (win.isMinimized()) win.restore();
      win.focus();
    } else createWindow(intent);
  });

  app.whenReady().then(() => {
    handleAssetProtocol();
    startCore();
    ipcMain.handle('update:state', () => updater.state());
    ipcMain.handle('update:check', async () => { await updater.check(true); return updater.state(); });
    ipcMain.handle('update:install', async (_e, force: unknown) => {
      if (updater.state().status !== 'ready') return { installed: false, blocked: [] };
      const blocked = force === true ? [] : await probeAll();
      if (blocked.length) return { installed: false, blocked };
      return { installed: updater.install(), blocked: [] };
    });
    updater.start();
    ipcMain.handle('window:context', (e) => ({ project: contexts.get(e.sender.id) ?? null }));
    ipcMain.handle('window:open-project', async (e, path: unknown) => {
      let folder = typeof path === 'string' && isAbsolute(path) ? path : null;
      if (!folder) {
        const win = BrowserWindow.fromWebContents(e.sender)!;
        const r = await dialog.showOpenDialog(win, { title: 'Open folder as project', properties: ['openDirectory', 'createDirectory'] });
        folder = r.canceled ? null : r.filePaths[0] ?? null;
      }
      if (!folder || !existsSync(folder) || !statSync(folder).isDirectory()) return null;
      openProject(folder);
      return projectRoot(folder);
    });
    ipcMain.handle('dialog:open', async (e) => {
      const win = BrowserWindow.fromWebContents(e.sender)!;
      const r = await dialog.showOpenDialog(win, { filters: [{ name: 'ArchaDev', extensions: ['archa'] }], properties: ['openFile'] });
      return r.canceled ? null : r.filePaths[0];
    });
    ipcMain.handle('dialog:save', async (e, suggested: string) => {
      const win = BrowserWindow.fromWebContents(e.sender)!;
      const r = await dialog.showSaveDialog(win, { defaultPath: suggested, filters: [{ name: 'ArchaDev', extensions: ['archa'] }] });
      return r.canceled ? null : r.filePath;
    });
    ipcMain.handle('dialog:export', async (e, suggested: string, ext: string) => {
      const win = BrowserWindow.fromWebContents(e.sender)!;
      const r = await dialog.showSaveDialog(win, { defaultPath: suggested, filters: [{ name: ext.toUpperCase(), extensions: [ext] }] });
      return r.canceled ? null : r.filePath;
    });
    // PDF (blueprint RENDERING/05): the core's multi-page HTML, printed page by page; progress goes back to the sender.
    const pdfArgs = z.object({
      jobId: z.string().min(1).max(64),
      html: z.string().max(200_000_000),
      pages: z.array(z.object({ name: z.string().max(500), width: z.number().positive().max(20_000), height: z.number().positive().max(20_000) })).min(1).max(500),
      path: z.string().min(1).max(4096),
      title: z.string().max(500).optional(),
      settings: pdfSettingsSchema,
    });
    const pdfCancel = new Set<string>();
    ipcMain.handle('export:pdf', async (e, args: unknown) => {
      const a = pdfArgs.safeParse(args);
      if (!a.success || !isAbsolute(a.data.path)) return { error: 'Invalid PDF export request' };
      const { jobId, ...job } = a.data;
      const name = basename(job.path);
      try {
        const r = await exportPdf(job, (p) => { if (!e.sender.isDestroyed()) e.sender.send('export:pdf-progress', { jobId, ...p }); }, () => pdfCancel.has(jobId));
        notify(`Export done: ${name}`, `${formatBytes(r.bytes)} · ${(r.ms / 1000).toFixed(1)} s${r.files.length > 1 ? ` · ${r.files.length} files` : ''}`, () => { if (r.files.length > 1) shell.showItemInFolder(r.files[0]!); else void shell.openPath(r.files[0]!); });
        return r;
      } catch (err) {
        if (err instanceof PdfCancelled) return { cancelled: true };
        notify(`Export failed: ${name}`, (err as Error).message, () => BrowserWindow.fromWebContents(e.sender)?.focus());
        return { error: (err as Error).message };
      } finally {
        pdfCancel.delete(jobId);
      }
    });
    // Website (blueprint RENDERING/06): the core's pages + the pictures and fonts to copy; written in the background.
    const siteCancel = new Set<string>();
    ipcMain.handle('export:website', async (e, args: unknown) => {
      const a = websiteJobSchema.safeParse(args);
      if (!a.success || !isAbsolute(a.data.dir)) return { error: 'Invalid website export request' };
      const { jobId, ...job } = a.data;
      const name = basename(job.dir);
      try {
        const r = await exportWebsite(job, (p) => { if (!e.sender.isDestroyed()) e.sender.send('export:website-progress', { jobId, ...p }); }, () => siteCancel.has(jobId));
        notify(`Website exported: ${name}`, `${r.files} files · ${formatBytes(r.bytes)}${r.savedBytes > 0 ? ` (pictures ${formatBytes(r.savedBytes)} smaller)` : ''} · ${(r.ms / 1000).toFixed(1)} s`, () => { void shell.openExternal(pathToFileURL(r.index).href); });
        if (job.settings.openAfter) void shell.openExternal(pathToFileURL(r.index).href);
        return r;
      } catch (err) {
        if (err instanceof WebsiteCancelled) return { cancelled: true };
        notify(`Website export failed: ${name}`, (err as Error).message, () => BrowserWindow.fromWebContents(e.sender)?.focus());
        return { error: (err as Error).message };
      } finally {
        siteCancel.delete(jobId);
      }
    });
    // Preview builds go to a temp folder per site (replaced each time), never somewhere the person picked.
    ipcMain.handle('export:website-preview-dir', (_e, name: unknown) => join(app.getPath('temp'), 'archadev-preview', String(name ?? 'site').replace(/[^A-Za-z0-9_-]+/g, '-').slice(0, 60) || 'site'));
    ipcMain.on('export:website-cancel', (_e, jobId: unknown) => { if (typeof jobId === 'string') siteCancel.add(jobId); });
    // Preview: an exported (or temporary) index.html in the person's default browser.
    ipcMain.handle('shell:open-html', async (_e, path: unknown) => {
      if (typeof path !== 'string' || !isAbsolute(path) || !existsSync(path) || !/\.html?$/i.test(path)) return 'File not found';
      await shell.openExternal(pathToFileURL(path).href);
      return '';
    });
    ipcMain.handle('shell:open-file', async (_e, path: unknown) => {
      if (typeof path !== 'string' || !isAbsolute(path) || !existsSync(path) || !statSync(path).isFile()) return 'File not found';
      return shell.openPath(path);
    });
    ipcMain.handle('shell:show-item', async (_e, path: unknown) => {
      if (typeof path === 'string' && isAbsolute(path) && existsSync(path)) shell.showItemInFolder(path);
    });
    ipcMain.on('export:pdf-cancel', (_e, jobId: unknown) => { if (typeof jobId === 'string') pdfCancel.add(jobId); });
    ipcMain.handle('embed:screenshot', async (e, args: unknown) => {
      const a = embedShotArgs.safeParse(args);
      if (!a.success) return { error: 'Invalid screenshot request' };
      try { return { path: await saveEmbedShot(e.sender, a.data) }; } catch (err) { return { error: (err as Error).message }; }
    });
    ipcMain.handle('dialog:folder', async (e, title: string) => {
      const win = BrowserWindow.fromWebContents(e.sender)!;
      const r = await dialog.showOpenDialog(win, { title, properties: ['openDirectory', 'showHiddenFiles'] });
      return r.canceled ? null : r.filePaths[0];
    });
    ipcMain.handle('shell:open-path', async (_e, path: string) => {
      if (typeof path !== 'string' || !existsSync(path) || !statSync(path).isDirectory()) return 'Folder not found';
      return shell.openPath(path);
    });
    // On-device background removal: a foreground mask for a 1024×1024 RGB image (model downloaded on first use).
    ipcMain.handle('ml:segment', async (e, args: unknown) => {
      const a = segmentArgs.safeParse(args);
      if (!a.success) return { error: 'Invalid background removal request' };
      try { return { mask: await segment(a.data.rgb, e.sender) }; } catch (err) { return { error: (err as Error).message }; }
    });
    const rect = z.object({ x: z.number(), y: z.number(), width: z.number(), height: z.number() }).nullable();
    ipcMain.on('browser:bounds', (e, r: unknown) => {
      const parsed = rect.safeParse(r);
      const win = BrowserWindow.fromWebContents(e.sender);
      if (!parsed.success || !win) return;
      if (parsed.data) browsers.manager(win).setBounds(parsed.data);
      else browsers.existing(win)?.setBounds(null);
    });
    ipcMain.handle('browser:state', (e) => {
      const win = BrowserWindow.fromWebContents(e.sender);
      return (win && browsers.existing(win)?.state()) || emptyBrowserState();
    });
    const uiAction = z.enum(['navigate', 'back', 'forward', 'reload', 'stop', 'devtools', 'new', 'switch', 'close']);
    ipcMain.handle('browser:ui', async (e, action: unknown, arg: unknown) => {
      const win = BrowserWindow.fromWebContents(e.sender);
      const a = uiAction.safeParse(action);
      if (!win) return 'No window';
      if (!a.success || (arg !== undefined && typeof arg !== 'string')) return 'Invalid browser action';
      try { await browsers.manager(win).ui(a.data, arg as string | undefined); return null; } catch (err) { return (err as Error).message; }
    });
    const first = parseArgv(process.argv, process.cwd());
    if (first.kind === 'project') openProject(first.path);
    else createWindow(first);
  });

  // The core host saves or backs up unsaved work before it exits; quitting waits for it (at most 5 s).
  let coreFlushed = false;
  let quitProbed = false;
  app.on('before-quit', (e) => {
    // A ready update installs on quit; not over a running agent or unsaved work in any window (they are backed up, not installed over).
    if (!quitProbed && updater.state().status === 'ready') {
      quitProbed = true;
      e.preventDefault();
      void probeAll().then((blocked) => {
        if (blocked.length) { autoUpdater.autoInstallOnAppQuit = false; console.warn(`[updater] install on quit skipped: ${blocked.map((b) => b.window).join(', ')}`); }
      }).finally(() => app.quit());
      return;
    }
    quitting = true;
    stopMlHost();
    void flushBrowserSession();
    if (coreFlushed || !core) return;
    e.preventDefault();
    const proc = core;
    const done = () => { if (coreFlushed) return; coreFlushed = true; clearTimeout(timer); app.quit(); };
    const timer = setTimeout(done, 5000);
    proc.once('exit', done);
    proc.postMessage({ type: 'shutdown' });
  });
  app.on('window-all-closed', () => { if (process.platform !== 'darwin') app.quit(); });
  app.on('activate', () => { if (BrowserWindow.getAllWindows().length === 0) createWindow(); });
}
