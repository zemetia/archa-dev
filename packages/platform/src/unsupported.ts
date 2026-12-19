import type { PlatformAdapter, PlatformKind } from './adapter';
import { UnsupportedError } from './errors';

/** Builds an adapter whose every capability throws `UnsupportedError`; real adapters override what they have. */
export function unsupportedAdapter(kind: PlatformKind): PlatformAdapter {
  const no = (capability: string) => (): never => {
    throw new UnsupportedError(capability, kind);
  };
  const fail = (capability: string) => () => Promise.reject(new UnsupportedError(capability, kind));
  return {
    kind,
    documents: {
      list: fail('documents.list'),
      create: fail('documents.create'),
      get: fail('documents.get'),
      delete: fail('documents.delete'),
    },
    files: {
      openDialog: fail('files.openDialog'),
      saveDialog: fail('files.saveDialog'),
      pickFolder: fail('files.pickFolder'),
      openPath: fail('files.openPath'),
      showInFolder: fail('files.showInFolder'),
    },
    export: {
      pdf: fail('export.pdf'),
      cancelPdf: no('export.cancelPdf'),
      onPdfProgress: no('export.onPdfProgress'),
      document: fail('export.document'),
    },
    browser: {
      setBounds: no('browser.setBounds'),
      getState: fail('browser.getState'),
      ui: fail('browser.ui'),
      onState: no('browser.onState'),
    },
    notifications: { notify: fail('notifications.notify') },
    updater: { check: fail('updater.check') },
    agent: { run: fail('agent.run') },
  };
}
