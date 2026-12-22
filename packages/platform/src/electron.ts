import type { PlatformAdapter } from './adapter';
import { unsupportedAdapter } from './unsupported';

/** The subset of the Electron preload bridge (`window.archa`) this adapter uses. */
interface ArchaBridge {
  showOpenDialog(): Promise<string | null>;
  showSaveDialog(suggested: string): Promise<string | null>;
  pickFolder(title: string): Promise<string | null>;
  openFile(path: string): Promise<string>;
  showInFolder(path: string): Promise<void>;
  exportPdf(args: unknown): Promise<never>;
  cancelPdf(jobId: string): void;
  onPdfProgress(cb: (p: never) => void): () => void;
  browser: {
    setBounds(r: { x: number; y: number; width: number; height: number } | null): void;
    getState(): Promise<unknown>;
    ui(action: string, arg?: string): Promise<string | null>;
    onState(cb: (state: unknown) => void): () => void;
  };
}

/**
 * Adapter over the existing Electron preload (`window.archa`). Documents, agent and updater are not on
 * the bridge: Electron reaches them through the core RPC / main process, so they stay unsupported here
 * until the Electron-side wiring is added (migration phase 1, docs/blueprint/03-migration-phases.md).
 */
export function createElectronAdapter(
  bridge: ArchaBridge = (globalThis as { archa?: ArchaBridge }).archa as ArchaBridge,
): PlatformAdapter {
  const base = unsupportedAdapter('electron');
  return {
    ...base,
    files: {
      ...base.files,
      openDialog: () => bridge.showOpenDialog(),
      saveDialog: (name) => bridge.showSaveDialog(name),
      pickFolder: (title) => bridge.pickFolder(title),
      openPath: (path) => bridge.openFile(path),
      showInFolder: (path) => bridge.showInFolder(path),
    },
    export: {
      ...base.export,
      pdf: (args) => bridge.exportPdf(args),
      cancelPdf: (id) => bridge.cancelPdf(id),
      onPdfProgress: (cb) => bridge.onPdfProgress(cb),
    },
    browser: {
      ...base.browser,
      setBounds: (r) => bridge.browser.setBounds(r),
      getState: () => bridge.browser.getState(),
      navigate: async (url) => {
        await bridge.browser.ui('navigate', url);
      },
      snapshot: () => Promise.reject(new Error('browser.snapshot is not available in Electron')),
      ui: (a, arg) => bridge.browser.ui(a, arg),
      onState: (cb) => bridge.browser.onState(cb),
    },
    notifications: { notify: webNotify },
  };
}

async function webNotify(title: string, body: string): Promise<void> {
  if (typeof Notification === 'undefined') return;
  if (Notification.permission === 'default') await Notification.requestPermission();
  if (Notification.permission === 'granted') new Notification(title, { body });
}
