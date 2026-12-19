import { contextBridge, ipcRenderer } from 'electron';
import type { PdfSettings, WebsiteJob, WebsiteProgress, WebsiteResult } from '@archa/protocol';

type PdfExportArgs = { jobId: string; html: string; pages: Array<{ name: string; width: number; height: number }>; path: string; title?: string; settings: PdfSettings };
type PdfExportReply = { files: string[]; bytes: number; ms: number } | { cancelled: true } | { error: string };
type PdfProgressEvent = { jobId: string; phase: 'load' | 'images' | 'page' | 'finish'; done: number; total: number };

// The core MessagePort cannot cross contextBridge, so it is forwarded with window.postMessage.
ipcRenderer.on('core-port', (e) => {
  window.postMessage({ type: 'archa:core-port' }, '*', e.ports);
});

contextBridge.exposeInMainWorld('archa', {
  platform: process.platform,
  showOpenDialog: (): Promise<string | null> => ipcRenderer.invoke('dialog:open'),
  showSaveDialog: (suggested: string): Promise<string | null> => ipcRenderer.invoke('dialog:save', suggested),
  showExportDialog: (suggested: string, ext: string): Promise<string | null> => ipcRenderer.invoke('dialog:export', suggested, ext),
  /** Prints the core's multi-page HTML to PDF with the given quality settings (blueprint RENDERING/05). */
  exportPdf: (args: PdfExportArgs): Promise<PdfExportReply> => ipcRenderer.invoke('export:pdf', args),
  cancelPdf: (jobId: string) => ipcRenderer.send('export:pdf-cancel', jobId),
  onPdfProgress: (cb: (p: PdfProgressEvent) => void) => {
    const h = (_e: unknown, p: PdfProgressEvent) => cb(p);
    ipcRenderer.on('export:pdf-progress', h);
    return () => { ipcRenderer.off('export:pdf-progress', h); };
  },
  /** Writes a website export (pages, shrunk pictures, fonts, .zip) in the background (blueprint RENDERING/06). */
  exportWebsite: (job: WebsiteJob): Promise<WebsiteResult | { cancelled: true } | { error: string }> => ipcRenderer.invoke('export:website', job),
  /** Temp folder for a website preview of this site name. */
  websitePreviewDir: (name: string): Promise<string> => ipcRenderer.invoke('export:website-preview-dir', name),
  cancelWebsite: (jobId: string) => ipcRenderer.send('export:website-cancel', jobId),
  onWebsiteProgress: (cb: (p: WebsiteProgress) => void) => {
    const h = (_e: unknown, p: WebsiteProgress) => cb(p);
    ipcRenderer.on('export:website-progress', h);
    return () => { ipcRenderer.off('export:website-progress', h); };
  },
  /** Opens a .html file in the default browser (website preview). */
  openHtml: (path: string): Promise<string> => ipcRenderer.invoke('shell:open-html', path),
  /** JPG of a canvas web page: `wide` at desktop width or the `object` as shown; asks where to save. */
  embedScreenshot: (webContentsId: number, mode: 'wide' | 'object'): Promise<{ path?: string | null; error?: string }> => ipcRenderer.invoke('embed:screenshot', { webContentsId, mode }),
  /** Foreground mask of a 1024×1024 RGB image (background removal); the model downloads on first use. */
  segment: (rgb: Uint8Array): Promise<{ mask?: Uint8Array; error?: string }> => ipcRenderer.invoke('ml:segment', { rgb }),
  onModelProgress: (cb: (p: { received: number; total: number }) => void) => {
    const h = (_e: unknown, p: { received: number; total: number }) => cb(p);
    ipcRenderer.on('model:progress', h);
    return () => { ipcRenderer.off('model:progress', h); };
  },
  /** Opens an exported file with its default app / selects it in Explorer. */
  openFile: (path: string): Promise<string> => ipcRenderer.invoke('shell:open-file', path),
  showInFolder: (path: string): Promise<void> => ipcRenderer.invoke('shell:show-item', path),
  pickFolder: (title: string): Promise<string | null> => ipcRenderer.invoke('dialog:folder', title),
  openFolder: (path: string): Promise<string> => ipcRenderer.invoke('shell:open-path', path),
  /** App updates (blueprint APP_UI/ updates doc): state is pushed by main; check is the manual button. */
  update: {
    getState: (): Promise<unknown> => ipcRenderer.invoke('update:state'),
    check: (): Promise<unknown> => ipcRenderer.invoke('update:check'),
    install: (force?: boolean): Promise<unknown> => ipcRenderer.invoke('update:install', force === true),
    /** Main asks what a restart would lose in this window; `answer` returns it. */
    onProbe: (answer: () => unknown) => {
      const h = (_e: unknown, id: number) => { ipcRenderer.send('update:probe-reply', id, answer()); };
      ipcRenderer.on('update:probe', h);
      return () => { ipcRenderer.off('update:probe', h); };
    },
    onState: (cb: (state: unknown) => void) => {
      const h = (_e: unknown, s: unknown) => cb(s);
      ipcRenderer.on('update:state', h);
      return () => { ipcRenderer.off('update:state', h); };
    },
  },
  /** The folder this window works in (project), or null for the public window. */
  windowContext: (): Promise<{ project: string | null }> => ipcRenderer.invoke('window:context'),
  /** Opens a folder as a project in its own window (asks for one without a path); resolves to its root. */
  openProject: (path?: string): Promise<string | null> => ipcRenderer.invoke('window:open-project', path),
  onOpenIntent:(cb: (intent: { kind: string; path?: string }) => void) => {
    ipcRenderer.on('open-intent', (_e, intent) => cb(intent));
  },
  // In-app browser (blueprint BROWSER): the pane reports where pages go; main pushes tab state.
  browser: {
    setBounds: (r: { x: number; y: number; width: number; height: number } | null) => ipcRenderer.send('browser:bounds', r),
    getState: () => ipcRenderer.invoke('browser:state'),
    ui: (action: string, arg?: string): Promise<string | null> => ipcRenderer.invoke('browser:ui', action, arg),
    onState: (cb: (state: unknown) => void) => {
      const h = (_e: unknown, s: unknown) => cb(s);
      ipcRenderer.on('browser:state', h);
      return () => { ipcRenderer.off('browser:state', h); };
    },
    onReveal: (cb: () => void) => {
      const h = () => cb();
      ipcRenderer.on('browser:reveal', h);
      return () => { ipcRenderer.off('browser:reveal', h); };
    },
    onToggle: (cb: () => void) => {
      const h = () => cb();
      ipcRenderer.on('browser:toggle', h);
      return () => { ipcRenderer.off('browser:toggle', h); };
    },
  },
});
