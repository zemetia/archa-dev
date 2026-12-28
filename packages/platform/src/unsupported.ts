import type { PlatformAdapter, PlatformKind, Unsubscribe } from './adapter';
import { UnsupportedError } from './errors';
import { createStubBridge } from './legacy/stub-bridge';

/** Builds an adapter whose every capability throws `UnsupportedError`; real adapters override what they have. */
export function unsupportedAdapter(kind: PlatformKind): PlatformAdapter {
  const no = (capability: string) => (): never => {
    throw new UnsupportedError(capability, kind);
  };
  // Event subscriptions are quiet: no capability means no events. The actions themselves still throw.
  const quiet = () => (): Unsubscribe => () => {};
  const fail = (capability: string) => () => Promise.reject(new UnsupportedError(capability, kind));
  return {
    kind,
    // TAURI-PORT: legacy preload bridge stubbed until each stage is wired to Tauri commands.
    archa: createStubBridge(),
    documents: {
      list: fail('documents.list'),
      create: fail('documents.create'),
      get: fail('documents.get'),
      delete: fail('documents.delete'),
      open: fail('documents.open'),
      save: fail('documents.save'),
      getState: fail('documents.getState'),
      listProjectFiles: fail('documents.listProjectFiles'),
      readAsset: fail('documents.readAsset'),
      applyOps: fail('documents.applyOps'),
      undo: fail('documents.undo'),
      redo: fail('documents.redo'),
      rename: fail('documents.rename'),
      onChanged: quiet(),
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
      onPdfProgress: quiet(),
      document: fail('export.document'),
      website: fail('export.website'),
      cancel: fail('export.cancel'),
      onProgress: quiet(),
    },
    imaging: {
      chromaKey: fail('imaging.chromaKey'),
      process: fail('imaging.process'),
    },
    glossary: {
      search: fail('glossary.search'),
      get: fail('glossary.get'),
      list: fail('glossary.list'),
    },
    plugins: {
      list: fail('plugins.list'),
      install: fail('plugins.install'),
      uninstall: fail('plugins.uninstall'),
      removeBackground: fail('plugins.removeBackground'),
      onProgress: quiet(),
    },
    browser: {
      setBounds: no('browser.setBounds'),
      navigate: fail('browser.navigate'),
      snapshot: fail('browser.snapshot'),
      getState: fail('browser.getState'),
      ui: fail('browser.ui'),
      importCapture: fail('browser.importCapture'),
      onState: quiet(),
    },
    notifications: { notify: fail('notifications.notify') },
    updater: { check: fail('updater.check') },
    agent: {
      run: fail('agent.run'),
      runCli: fail('agent.runCli'),
      stopRun: fail('agent.stopRun'),
      onEvent: quiet(),
      getIpcStatus: async () => ({ listening: false, connectedAgents: 0 }),
      onChanged: quiet(),
      providersOverview: fail('agent.providersOverview'),
      providersSetKey: fail('agent.providersSetKey'),
      providersSelect: fail('agent.providersSelect'),
      providersModels: fail('agent.providersModels'),
      providersTest: fail('agent.providersTest'),
      aiComplete: fail('agent.aiComplete'),
      aiGenerateImage: fail('agent.aiGenerateImage'),
      aiDecide: fail('agent.aiDecide'),
      listAdapters: fail('agent.listAdapters'),
      probeAdapters: fail('agent.probeAdapters'),
      listModels: fail('agent.listModels'),
      chatList: fail('agent.chatList'),
      chatAppend: fail('agent.chatAppend'),
      chatDeleteThread: fail('agent.chatDeleteThread'),
      memoryList: fail('agent.memoryList'),
      memoryRemember: fail('agent.memoryRemember'),
      memoryForget: fail('agent.memoryForget'),
      memoryRecall: fail('agent.memoryRecall'),
      orchestraDelegate: fail('agent.orchestraDelegate'),
      orchestraTell: fail('agent.orchestraTell'),
      orchestraWait: fail('agent.orchestraWait'),
      orchestraList: fail('agent.orchestraList'),
      skillsList: fail('agent.skillsList'),
      skillsRead: fail('agent.skillsRead'),
      readSkill: fail('agent.readSkill'),
    },
    window: {
      minimize: fail('window.minimize'),
      toggleMaximize: fail('window.toggleMaximize'),
      close: fail('window.close'),
      isMaximized: async () => false,
      startDragging: fail('window.startDragging'),
      zoomSettings: fail('window.zoomSettings'),
      setZoomOptions: fail('window.setZoomOptions'),
      onResized: quiet(),
    },
  };
}
