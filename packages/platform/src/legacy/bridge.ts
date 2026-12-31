import type { BrowserState, Message, PdfSettings, WebsiteJob, WebsiteProgress, WebsiteResult } from '@archa/protocol';

/*
 * TAURI-PORT: the shape of the old Electron preload bridge (`window.archa`, apps/desktop/src/preload/index.ts),
 * kept with the SAME names and signatures so the copied renderer (apps/desktop/ui/src/legacy) needs no logic
 * changes. Reached through `getPlatform().archa`. Every method is a stub for now (see stub-bridge.ts); each one
 * is replaced by a real Tauri command at the stage listed in docs/knowledge/electron-ipc-inventory.md.
 */

export type BrowserUiAction =
  | 'navigate'
  | 'back'
  | 'forward'
  | 'reload'
  | 'stop'
  | 'devtools'
  | 'new'
  | 'switch'
  | 'close';

export interface PdfExportArgs {
  jobId: string;
  docId?: string;
  /** Node IDs to export in order (Selection / Range). Omit to export all visible frames. */
  nodeIds?: string[];
  html: string;
  pages: Array<{ name: string; width: number; height: number }>;
  path: string;
  title?: string;
  settings: PdfSettings;
  /** TAURI-PORT: where the renderer laid every node out (Rust has no font metrics for text sizes). */
  geometry?: Array<{ id: string; x: number; y: number; width: number; height: number }>;
}
export type PdfExportReply =
  | { files: string[]; bytes: number; ms: number }
  | { cancelled: true }
  | { error: string };
export interface PdfProgressEvent {
  jobId: string;
  phase: 'load' | 'images' | 'page' | 'finish';
  done: number;
  total: number;
}

/**
 * The renderer's link to the core host: `RpcClient` (@archa/protocol) sends `Message`s through `send` and receives
 * replies and events through `onMessage`. Electron: a MessagePort. Tauri (later): `archa-api` commands + events.
 */
export interface CoreTransport {
  send(msg: Message): void;
  onMessage(cb: (msg: Message) => void): void;
}

export interface ArchaBridge {
  platform: string;
  /** Replaces the `archa:core-port` window message of the Electron preload (TAURI-PORT addition). */
  connectCore(): Promise<CoreTransport>;
  showOpenDialog(): Promise<string | null>;
  showSaveDialog(suggested: string): Promise<string | null>;
  showExportDialog(suggested: string, ext: string): Promise<string | null>;
  exportPdf(args: PdfExportArgs): Promise<PdfExportReply>;
  cancelPdf(jobId: string): void;
  onPdfProgress(cb: (p: PdfProgressEvent) => void): () => void;
  exportWebsite(job: WebsiteJob): Promise<WebsiteResult | { cancelled: true } | { error: string }>;
  websitePreviewDir(name: string): Promise<string>;
  cancelWebsite(jobId: string): void;
  onWebsiteProgress(cb: (p: WebsiteProgress) => void): () => void;
  openHtml(path: string): Promise<string>;
  /** TAURI-PORT: writes generated export files (HTML, CSS, assets) inside a folder the person chose; returns the paths. */
  writeExportFiles(dir: string, files: Array<{ path: string; text?: string; base64?: string }>): Promise<string[]>;
  embedScreenshot(
    webContentsId: number,
    mode: 'wide' | 'object',
  ): Promise<{ path?: string | null; error?: string }>;
  segment(rgb: Uint8Array): Promise<{ mask?: Uint8Array; error?: string }>;
  onModelProgress(cb: (p: { received: number; total: number }) => void): () => void;
  update: {
    getState(): Promise<unknown>;
    check(): Promise<unknown>;
    install(force?: boolean): Promise<unknown>;
    onProbe(answer: () => unknown): () => void;
    onState(cb: (state: unknown) => void): () => void;
  };
  openFile(path: string): Promise<string>;
  showInFolder(path: string): Promise<void>;
  pickFolder(title: string): Promise<string | null>;
  openFolder(path: string): Promise<string>;
  windowContext(): Promise<{ project: string | null }>;
  openProject(path?: string): Promise<string | null>;
  onOpenIntent(cb: (intent: { kind: string; path?: string }) => void): void;
  browser: {
    setBounds(r: { x: number; y: number; width: number; height: number } | null): void;
    getState(): Promise<BrowserState>;
    ui(action: BrowserUiAction, arg?: string): Promise<string | null>;
    onState(cb: (state: BrowserState) => void): () => void;
    onReveal(cb: () => void): () => void;
    onToggle(cb: () => void): () => void;
  };
}
