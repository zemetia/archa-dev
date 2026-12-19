import type { BrowserState, WebsiteJob, WebsiteProgress, WebsiteResult } from '@archa/protocol';

export type BrowserUiAction = 'navigate' | 'back' | 'forward' | 'reload' | 'stop' | 'devtools' | 'new' | 'switch' | 'close';

declare global {
  interface Window {
    archa: {
      platform: string;
      showOpenDialog(): Promise<string | null>;
      showSaveDialog(suggested: string): Promise<string | null>;
      showExportDialog(suggested: string, ext: string): Promise<string | null>;
      exportPdf(args: { jobId: string; html: string; pages: Array<{ name: string; width: number; height: number }>; path: string; title?: string; settings: import('@archa/protocol').PdfSettings }): Promise<{ files: string[]; bytes: number; ms: number } | { cancelled: true } | { error: string }>;
      cancelPdf(jobId: string): void;
      openFile(path: string): Promise<string>;
      showInFolder(path: string): Promise<void>;
      onPdfProgress(cb: (p: { jobId: string; phase: 'load' | 'images' | 'page' | 'finish'; done: number; total: number }) => void): () => void;
      exportWebsite(job: WebsiteJob): Promise<WebsiteResult | { cancelled: true } | { error: string }>;
      websitePreviewDir(name: string): Promise<string>;
      cancelWebsite(jobId: string): void;
      onWebsiteProgress(cb: (p: WebsiteProgress) => void): () => void;
      openHtml(path: string): Promise<string>;
      embedScreenshot(webContentsId: number, mode: 'wide' | 'object'): Promise<{ path?: string | null; error?: string }>;
      segment(rgb: Uint8Array): Promise<{ mask?: Uint8Array; error?: string }>;
      onModelProgress(cb: (p: { received: number; total: number }) => void): () => void;
      update: {
        getState(): Promise<unknown>;
        check(): Promise<unknown>;
        install(force?: boolean): Promise<unknown>;
        onProbe(answer: () => unknown): () => void;
        onState(cb: (state: unknown) => void): () => void;
      };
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
    };
  }
}
