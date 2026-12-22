import type {
  AgentRunRequest,
  BrowserStatus,
  ExportProgress,
  Id,
  PluginDownloadProgress,
  PluginStatus,
  QualityPreset,
  RemoveBackgroundResult,
  UpdateStatus,
} from '@archa/bindings';
import { presetOf } from '@archa/protocol';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import type { IpcStatus, PlatformAdapter, Unsubscribe } from './adapter';
import { PlatformError } from './errors';
import { createTauriCore } from './legacy/tauri-core';
import { unsupportedAdapter } from './unsupported';

/** Event names emitted by `apps/desktop/src/events.rs`. Keep in sync. */
const EVENT_DOCUMENT_CHANGED = 'document:changed';
const EVENT_AGENTS_CHANGED = 'agents:changed';
const EVENT_AGENT_EVENT = 'agent:event';
const EVENT_EXPORT_PROGRESS = 'export:progress';
const EVENT_PLUGIN_PROGRESS = 'plugin:progress';

/** The shell rejects with `{ code, message }` (`CommandError`); surface it as a real `Error`. */
async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (e) {
    if (typeof e === 'object' && e !== null && 'code' in e && 'message' in e) {
      throw new PlatformError(String(e.code), String(e.message));
    }
    throw e instanceof Error ? e : new Error(String(e));
  }
}

function subscribe<T>(event: string, cb: (payload: T) => void): Unsubscribe {
  const stop = listen<T>(event, (e) => cb(e.payload));
  return () => {
    void stop.then((unlisten) => unlisten());
  };
}

/**
 * Adapter over the Rust shell's commands (`apps/desktop/src/commands`). Command names are the contract:
 * keep them in sync with `generate_handler!` in `apps/desktop/src/lib.rs`.
 * Dialogs, notifications and the browser view arrive with Tauri plugins as each phase lands.
 */
export function createTauriAdapter(): PlatformAdapter {
  const base = unsupportedAdapter('tauri');
  const documents: PlatformAdapter['documents'] = {
    list: () => call('list_documents'),
    create: (title) => call('create_document', { title }),
    get: (id) => call('get_document', { id }),
    delete: (id) => call('delete_document', { id }),
    open: (reference) => call('open_document', { reference }),
    save: (doc, path) => call('save_document', { doc, path }),
    getState: (doc) => call('get_state', { doc }),
    listProjectFiles: (folder) => call('list_project_files', { folder }),
    readAsset: (doc, src) => call<ArrayBuffer>('read_asset', { doc, src }),
    applyOps: (doc, ops) => call('apply_ops', { doc, ops }),
    undo: (doc) => call('undo_document', { doc }),
    redo: (doc) => call('redo_document', { doc }),
    rename: (doc, name) => call('rename_document', { doc, name }),
    onChanged: (cb) => subscribe<Id>(EVENT_DOCUMENT_CHANGED, cb),
  };
  const agent: PlatformAdapter['agent'] = {
    run: (request: AgentRunRequest) => call<string>('run_agent', { request }),
    runCli: (request) => call('run_agent_cli', { request }),
    onEvent: (cb) => subscribe<unknown>(EVENT_AGENT_EVENT, cb),
    getIpcStatus: () => call<IpcStatus>('ipc_status'),
    onChanged: (cb) => subscribe<number>(EVENT_AGENTS_CHANGED, cb),
    providersOverview: () => call('providers_overview'),
    providersSetKey: (provider, key) => call('providers_set_key', { provider, key }),
    providersSelect: (capability, provider, model) =>
      call('providers_select', { capability, provider, model }),
    providersModels: (provider, capability, refresh) =>
      call('providers_models', { provider, capability, refresh: refresh ?? false }),
    providersTest: (provider, key, capability, model) =>
      call('providers_test', { provider, key: key ?? null, capability: capability ?? null, model: model ?? null }),
    aiComplete: (request) => call('ai_complete', { request }),
    aiGenerateImage: (request) => call('ai_generate_image', { request }),
    aiDecide: (request) => call('ai_decide', { request }),
    listAdapters: () => call('list_agent_adapters'),
    listModels: (agentId) => call('list_agent_models', { agentId }),
    chatList: (docId) => call('chat_list', { docId }),
    chatAppend: (docId, message) => call('chat_append', { docId, message }),
    chatDeleteThread: (docId, threadId) => call('chat_delete_thread', { docId, threadId }),
    memoryList: (scope) => call('memory_list', { scope: scope ?? null }),
    memoryRemember: (key, text, scope) =>
      call('memory_remember', { key, text, scope: scope ?? null }),
    memoryForget: (key) => call<boolean>('memory_forget', { key }),
    memoryRecall: (query, scope) =>
      call('memory_recall', { query: query ?? null, scope: scope ?? null }),
    orchestraDelegate: (request) => call('orchestra_delegate', { request }),
    orchestraTell: (worker, message) => call('orchestra_tell', { worker, message }),
    orchestraWait: (workers) => call('orchestra_wait', { workers: workers ?? null }),
    orchestraList: (parentThreadId) =>
      call('orchestra_list', { parentThreadId: parentThreadId ?? null }),
  };
  const files: PlatformAdapter['files'] = {
    ...base.files,
    openDialog: () => call<string | null>('open_dialog'),
    saveDialog: (suggestedName) => call<string | null>('save_dialog', { suggestedName }),
  };
  const currentWindow = () => getCurrentWindow();
  return {
    ...base,
    // TAURI-PORT: wire Stage 2 document lifecycle, dialogs, live MCP status, and Stage 4 PDF export into legacy bridge.
    archa: {
      ...base.archa,
      connectCore: async () => createTauriCore(documents, agent),
      showOpenDialog: () => files.openDialog(),
      showSaveDialog: (suggested) => files.saveDialog(suggested),
      showExportDialog: (suggested) => files.saveDialog(suggested),
      exportPdf: async (args) => {
        if (!args.docId) return { error: 'No active document to export' };
        const matched = presetOf(args.settings);
        const quality: QualityPreset =
          matched !== 'custom'
            ? matched
            : args.settings.imageDpi <= 96
              ? 'draft'
              : args.settings.imageDpi <= 180
                ? 'standard'
                : args.settings.imageDpi <= 260
                  ? 'high'
                  : 'print';
        const qualityOverride = {
          dpi: args.settings.imageDpi,
          downsample_above: args.settings.downsampleAbove,
          image_format: args.settings.imageFormat,
          jpeg_quality: args.settings.jpegQuality,
          effect_dpi: args.settings.effectDpi,
          strip_metadata: args.settings.stripMetadata,
          grayscale: args.settings.color === 'gray',
        };
        const started = performance.now();
        try {
          const outcome = await call<{ path: string; bytes: number }>('export_document', {
            request: {
              id: args.docId,
              format: 'pdf',
              quality,
              path: args.path,
              job_id: args.jobId,
              ...(args.nodeIds && args.nodeIds.length > 0 ? { node_ids: args.nodeIds } : {}),
              quality_override: qualityOverride,
            },
          });
          return {
            files: [outcome.path],
            bytes: outcome.bytes,
            ms: Math.round(performance.now() - started),
          };
        } catch (e) {
          if (e instanceof PlatformError && e.code === 'cancelled') return { cancelled: true };
          const msg = e instanceof Error ? e.message : String(e);
          return { error: msg };
        }
      },
      cancelPdf: (jobId) => {
        void call<boolean>('cancel_export', { jobId }).catch(() => undefined);
      },
      onPdfProgress: (cb) =>
        subscribe<ExportProgress>(EVENT_EXPORT_PROGRESS, (p) =>
          cb({ jobId: p.job_id, phase: p.phase, done: p.done, total: p.total }),
        ),
    },
    documents,
    files,
    export: {
      ...base.export,
      document: (request) => call('export_document', { request }),
      cancel: (jobId) => call<boolean>('cancel_export', { jobId }),
      onProgress: (cb) => subscribe<ExportProgress>(EVENT_EXPORT_PROGRESS, cb),
    },
    plugins: {
      list: (baseUrl) => call<PluginStatus[]>('list_plugins', { baseUrl: baseUrl ?? null }),
      install: (pluginId, includeOptional, baseUrl) =>
        call<PluginStatus>('install_plugin', {
          pluginId,
          includeOptional,
          baseUrl: baseUrl ?? null,
        }),
      uninstall: (pluginId) => call<boolean>('uninstall_plugin', { pluginId }),
      removeBackground: (request) => call<RemoveBackgroundResult>('remove_background', { request }),
      onProgress: (cb) => subscribe<PluginDownloadProgress>(EVENT_PLUGIN_PROGRESS, cb),
    },
    browser: {
      ...base.browser,
      setBounds: (rect) => {
        void call('browser_set_bounds', { bounds: rect }).catch(() => undefined);
      },
      navigate: (url) => call('browser_navigate', { url }),
      snapshot: () => call<string>('browser_snapshot'),
      getState: () => call<BrowserStatus>('browser_status'),
    },
    updater: { check: () => call<UpdateStatus>('check_for_updates') },
    agent,
    window: {
      minimize: () => currentWindow().minimize(),
      toggleMaximize: () => currentWindow().toggleMaximize(),
      close: () => currentWindow().close(),
      isMaximized: () => currentWindow().isMaximized(),
      startDragging: () => currentWindow().startDragging(),
      onResized: (cb) => {
        const stop = currentWindow().onResized(() => cb());
        return () => {
          void stop.then((unlisten) => unlisten());
        };
      },
    },
  };
}
