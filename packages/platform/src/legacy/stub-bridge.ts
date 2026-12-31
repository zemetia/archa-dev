import type { BrowserState } from '@archa/protocol';
import type { ArchaBridge } from './bridge';
import { logOnce, notAvailableMessage, NotAvailableYetError } from './not-available';
import { createStubCore } from './stub-core';

const noop = (): void => {};
const noUnsubscribe = (): (() => void) => noop;

const EMPTY_BROWSER: BrowserState = { tabs: [], activeId: null, agent: null, emulated: null };

/**
 * Stub `window.archa`: every method of the old preload bridge exists with the same name and signature, but none
 * talks to a host yet. Dialogs answer "cancelled" (`null`), actions that return an error string return one,
 * subscriptions never fire. Each logs once with the stage that will replace it. The UI loads and is clickable.
 */
export function createStubBridge(): ArchaBridge {
  const cancelled = (capability: string, stage: number) => async (): Promise<null> => {
    logOnce(capability, stage);
    return null;
  };
  const failing = (capability: string, stage: number) => async (): Promise<string> => {
    logOnce(capability, stage);
    return notAvailableMessage(capability, stage);
  };
  const updateState = {
    status: 'disabled',
    currentVersion: '2.0.0',
    reason: notAvailableMessage('Auto-update', 5),
  };
  return {
    platform: 'win32',
    connectCore: async () => createStubCore(),
    showOpenDialog: cancelled('files.showOpenDialog', 4),
    showSaveDialog: cancelled('files.showSaveDialog', 4),
    showExportDialog: cancelled('files.showExportDialog', 1),
    exportPdf: async () => {
      logOnce('export.pdf', 1);
      return { error: notAvailableMessage('PDF export', 1) };
    },
    cancelPdf: () => logOnce('export.cancelPdf', 1),
    onPdfProgress: noUnsubscribe,
    exportWebsite: async () => {
      logOnce('export.website', 1);
      return { error: notAvailableMessage('Website export', 1) };
    },
    websitePreviewDir: async () => {
      logOnce('export.websitePreviewDir', 1);
      throw new NotAvailableYetError('Website preview', 1);
    },
    cancelWebsite: () => logOnce('export.cancelWebsite', 1),
    onWebsiteProgress: noUnsubscribe,
    openHtml: failing('shell.openHtml', 1),
    writeExportFiles: async () => {
      logOnce('export.writeFiles', 1);
      throw new NotAvailableYetError('Writing export files', 1);
    },
    embedScreenshot: async () => {
      logOnce('embed.screenshot', 8);
      return { error: notAvailableMessage('Page screenshot', 8) };
    },
    segment: async () => {
      logOnce('ml.segment', 7);
      return { error: notAvailableMessage('Background removal', 7) };
    },
    onModelProgress: noUnsubscribe,
    update: {
      getState: async () => updateState,
      check: async () => {
        logOnce('update.check', 5);
        return updateState;
      },
      install: async () => {
        logOnce('update.install', 5);
        return { installed: false, blocked: [] };
      },
      onProbe: noUnsubscribe,
      onState: noUnsubscribe,
    },
    openFile: failing('shell.openFile', 4),
    showInFolder: async () => logOnce('shell.showInFolder', 4),
    pickFolder: cancelled('files.pickFolder', 4),
    openFolder: failing('shell.openFolder', 4),
    windowContext: async () => ({ project: null }),
    openProject: cancelled('window.openProject', 4),
    onOpenIntent: noop,
    browser: {
      setBounds: noop,
      getState: async () => EMPTY_BROWSER,
      ui: failing('browser.ui', 8),
      onState: noUnsubscribe,
      onReveal: noUnsubscribe,
      onToggle: noUnsubscribe,
    },
  };
}
