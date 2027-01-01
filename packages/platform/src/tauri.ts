import type {
  AgentRunRequest,
  BrowserStatus,
  ChromaKeyResponse,
  ExportProgress,
  Id,
  PluginDownloadProgress,
  PluginStatus,
  ProcessImageResponse,
  QualityPreset,
  RemoveBackgroundResult,
  UpdateStatus,
  WebsiteWriteOutcome,
} from '@archa/bindings';
import { presetOf } from '@archa/protocol';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import type {
  DocumentChangedPayload,
  IpcStatus,
  PdfProgress,
  PlatformAdapter,
  Unsubscribe,
} from './adapter';
import { PlatformError } from './errors';
import { createTauriCore } from './legacy/tauri-core';
import { unsupportedAdapter } from './unsupported';

/** Event names emitted by `apps/desktop/src/events.rs`. Keep in sync. */
const EVENT_DOCUMENT_CHANGED = 'document:changed';
const EVENT_AGENTS_CHANGED = 'agents:changed';
const EVENT_AGENT_EVENT = 'agent:event';
const EVENT_EXPORT_PROGRESS = 'export:progress';
const EVENT_VIDEO_CHANGED = 'video:changed';
const EVENT_PLUGIN_PROGRESS = 'plugin:progress';
const EVENT_BROWSER_STATE = 'browser:state';
const EVENT_UPDATE_STATE = 'update:state';
const EVENT_UPDATE_PROBE = 'update:probe';
const EVENT_OPEN_INTENT = 'open-intent';

/** The project folder this window works in, injected by the shell for project windows (`null` = general window). */
function windowProject(): string | null {
  const v = (globalThis as { __ARCHA_PROJECT__?: unknown }).__ARCHA_PROJECT__;
  return typeof v === 'string' && v.length > 0 ? v : null;
}

/** The shell rejects with `{ code, message }` (`CommandError`); surface it as a real `Error`. */
function rethrow(e: unknown): never {
  if (typeof e === 'object' && e !== null && 'code' in e && 'message' in e) {
    throw new PlatformError(String(e.code), String(e.message));
  }
  throw e instanceof Error ? e : new Error(String(e));
}

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (e) {
    return rethrow(e);
  }
}

/** A raw-bytes command answers with an `ArrayBuffer` (or a number array on older webviews). */
function toBuffer(data: ArrayBuffer | number[]): ArrayBuffer {
  return data instanceof ArrayBuffer ? data : new Uint8Array(data).buffer;
}

function subscribe<T>(event: string, cb: (payload: T) => void): Unsubscribe {
  const stop = listen<T>(event, (e) => cb(e.payload));
  return () => {
    void stop.then((unlisten) => unlisten());
  };
}

/** The PDF card only knows the PDF phases; video phases (`frames`, `encode`) never reach it with its job ids. */
function pdfPhase(phase: ExportProgress['phase']): PdfProgress['phase'] {
  if (phase === 'frames') return 'page';
  return phase === 'encode' ? 'finish' : phase;
}

const SEGMENT_SIZE = 1024;

/** Converts a packed 1024×1024 RGB buffer from the legacy renderer into a PNG data URL. */
function rgbToPngDataUrl(rgb: Uint8Array, size: number): string {
  const canvas = document.createElement('canvas');
  canvas.width = size;
  canvas.height = size;
  const ctx = canvas.getContext('2d');
  if (!ctx) throw new Error('Could not acquire 2D canvas context for background removal');
  const rgba = ctx.createImageData(size, size);
  for (let i = 0, j = 0; i < rgb.length && j < rgba.data.length; i += 3, j += 4) {
    rgba.data[j] = rgb[i] ?? 0;
    rgba.data[j + 1] = rgb[i + 1] ?? 0;
    rgba.data[j + 2] = rgb[i + 2] ?? 0;
    rgba.data[j + 3] = 255;
  }
  ctx.putImageData(rgba, 0, 0);
  return canvas.toDataURL('image/png');
}

/** Decodes a PNG grayscale/RGBA mask data URL (or raw base64) into a `size × size` byte mask. */
async function decodeMaskBase64(b64: string, size: number): Promise<Uint8Array> {
  const src = b64.startsWith('data:') ? b64 : `data:image/png;base64,${b64}`;
  const img = new Image();
  img.src = src;
  await img.decode();
  const canvas = document.createElement('canvas');
  canvas.width = size;
  canvas.height = size;
  const ctx = canvas.getContext('2d', { willReadFrequently: true });
  if (!ctx) throw new Error('Could not acquire 2D canvas context to read mask');
  ctx.drawImage(img, 0, 0, size, size);
  const data = ctx.getImageData(0, 0, size, size).data;
  const mask = new Uint8Array(size * size);
  for (let i = 0, j = 0; i < mask.length; i += 1, j += 4) {
    mask[i] = data[j] ?? 0;
  }
  return mask;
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
    onChanged: (cb) =>
      subscribe<Id | DocumentChangedPayload>(EVENT_DOCUMENT_CHANGED, (payload) => {
        if (typeof payload === 'string') cb(payload);
        else cb(payload.id, payload);
      }),
  };
  const agent: PlatformAdapter['agent'] = {
    run: (request: AgentRunRequest) => call<string>('run_agent', { request }),
    runCli: (request) => call('run_agent_cli', { request }),
    stopRun: (runId) => call('stop_agent_run', { runId }),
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
      call('providers_test', {
        provider,
        key: key ?? null,
        capability: capability ?? null,
        model: model ?? null,
      }),
    aiComplete: (request) => call('ai_complete', { request }),
    aiGenerateImage: (request) => call('ai_generate_image', { request }),
    aiDecide: (request) => call('ai_decide', { request }),
    listAdapters: () => call('list_agent_adapters'),
    probeAdapters: () => call('probe_agent_adapters'),
    listModels: (agentId, refresh) => call('agent_model_catalog', { agentId, refresh }),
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
    skillsList: (docId) => call('skills_list', { docId: docId ?? null }),
    skillsRead: (id) => call<{ content: string }>('skills_read', { id }),
    readSkill: (name, file) =>
      call<{ text: string }>('agent_read_skill', { name, file: file ?? null }),
    accountsOverview: () => call('accounts_overview'),
    accountsCreate: (request) => call('accounts_create', { request }),
    accountsUpdate: (request) => call('accounts_update', { request }),
    accountsDelete: (id) => call<void>('accounts_delete', { id }),
    accountsCaptureHost: () => call('accounts_capture_host'),
    accountsUseOnHost: (id) => call<void>('accounts_use_on_host', { id }),
    accountsLoginStart: (id, email) => call('accounts_login_start', { id, email: email ?? null }),
    accountsLoginCode: (id, code) => call('accounts_login_code', { id, code }),
    accountsLoginCancel: (id) => call<void>('accounts_login_cancel', { id }),
    openExternalUrl: (url) => call<void>('open_external_url', { url }),
  };
  const files: PlatformAdapter['files'] = {
    ...base.files,
    openDialog: () => call<string | null>('open_dialog'),
    saveDialog: (suggestedName) => call<string | null>('save_dialog', { suggestedName }),
    pickFolder: (title) => call<string | null>('pick_folder', { title }),
  };
  const currentWindow = () => getCurrentWindow();
  return {
    ...base,
    // TAURI-PORT: wire Stage 2 document lifecycle, dialogs, live MCP status, and Stage 4 PDF export into legacy bridge.
    archa: {
      ...base.archa,
      connectCore: async () => createTauriCore(documents, agent, windowProject()),
      windowContext: async () => ({ project: windowProject() }),
      openProject: async (path) => {
        const folder = path ?? (await files.pickFolder('Open folder as project'));
        if (!folder) return null;
        try {
          return await call<string>('open_project_window', { path: folder });
        } catch {
          return null;
        }
      },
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
              ...(args.geometry?.length ? { geometry: args.geometry } : {}),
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
      exportWebsite: async (job) => {
        const { docId, files, assets, fonts, googleCss } = job.source;
        if (!docId) return { error: 'No active document to export' };
        const started = performance.now();
        try {
          const outcome = await call<WebsiteWriteOutcome>('export_website_source', {
            request: {
              id: docId,
              dir: job.dir,
              jobId: job.jobId,
              files,
              assets,
              fonts,
              googleCss,
              optimizeImages: job.settings.optimizeImages,
              localFonts: job.settings.localFonts,
              zip: job.settings.zip,
            },
          });
          if (job.settings.openAfter) {
            void call('open_exported_html', { path: outcome.index }).catch(() => undefined);
          }
          return {
            dir: outcome.dir,
            index: outcome.index,
            ...(outcome.zip ? { zip: outcome.zip } : {}),
            files: outcome.files,
            bytes: Number(outcome.bytes),
            savedBytes: Number(outcome.savedBytes),
            ms: Math.round(performance.now() - started),
          };
        } catch (e) {
          if (e instanceof PlatformError && e.code === 'cancelled') return { cancelled: true };
          return { error: e instanceof Error ? e.message : String(e) };
        }
      },
      websitePreviewDir: (name) => call<string>('website_preview_dir', { name }),
      cancelWebsite: (jobId) => {
        void call<boolean>('cancel_export', { jobId }).catch(() => undefined);
      },
      onWebsiteProgress: (cb) =>
        subscribe<ExportProgress>(EVENT_EXPORT_PROGRESS, (p) =>
          cb({
            jobId: p.job_id,
            phase: p.phase === 'images' ? 'images' : p.phase === 'finish' ? 'finish' : 'pages',
            done: p.done,
            total: p.total,
          }),
        ),
      openHtml: async (path) => {
        try {
          await call('open_exported_html', { path });
          return '';
        } catch (e) {
          return e instanceof Error ? e.message : String(e);
        }
      },
      showInFolder: async (path) => {
        await call('show_exported_in_folder', { path }).catch(() => undefined);
      },
      writeExportFiles: (dir, files) => call<string[]>('write_export_files', { dir, files }),
      cancelPdf: (jobId) => {
        void call<boolean>('cancel_export', { jobId }).catch(() => undefined);
      },
      onPdfProgress: (cb) =>
        subscribe<ExportProgress>(EVENT_EXPORT_PROGRESS, (p) =>
          cb({ jobId: p.job_id, phase: pdfPhase(p.phase), done: p.done, total: p.total }),
        ),
      segment: async (rgb) => {
        try {
          const imageBase64 = rgbToPngDataUrl(rgb, SEGMENT_SIZE);
          const result = await call<RemoveBackgroundResult>('remove_background', {
            request: { imageBase64 },
          });
          if (!result.maskBase64) {
            return { error: 'Background-remover plugin returned no mask' };
          }
          const mask = await decodeMaskBase64(result.maskBase64, SEGMENT_SIZE);
          return { mask };
        } catch (e) {
          const msg = e instanceof Error ? e.message : String(e);
          return { error: msg };
        }
      },
      onModelProgress: (cb) =>
        subscribe<PluginDownloadProgress>(EVENT_PLUGIN_PROGRESS, (p) =>
          cb({
            received: Number(p.overallTotal > 0n ? p.overallReceived : p.received),
            total: Number(p.overallTotal > 0n ? p.overallTotal : p.total),
          }),
        ),
      update: {
        getState: () => call('get_update_state'),
        check: () => call('check_update_state'),
        install: (force) => call('install_update', { force: force === true }),
        onProbe: (answer) =>
          subscribe<number>(EVENT_UPDATE_PROBE, (id) => {
            const raw = answer() as { unsaved?: string[]; running?: number } | null;
            void call('reply_update_probe', {
              id,
              unsaved: Array.isArray(raw?.unsaved) ? raw.unsaved : [],
              running: typeof raw?.running === 'number' ? raw.running : 0,
            }).catch(() => undefined);
          }),
        onState: (cb) => subscribe(EVENT_UPDATE_STATE, cb),
      },
      onOpenIntent: (cb) => {
        void listen<{ kind: string; path?: string }>(EVENT_OPEN_INTENT, (e) => cb(e.payload)).then(
          async () => {
            try {
              const pending = await call<Array<{ kind: string; path?: string }>>(
                'take_pending_open_intents',
              );
              for (const intent of pending) cb(intent);
            } catch {
              // Listener stays active even if replaying buffered intents fails.
            }
          },
        );
      },
      browser: {
        setBounds: (rect) => {
          void call('browser_set_bounds', { bounds: rect }).catch(() => undefined);
        },
        getState: () => call('browser_get_state'),
        ui: async (action, arg) => {
          try {
            await call('browser_ui', { action, arg: arg ?? null });
            return null;
          } catch (e) {
            return e instanceof Error ? e.message : String(e);
          }
        },
        onState: (cb) => subscribe(EVENT_BROWSER_STATE, cb),
        onReveal: () => () => undefined,
        onToggle: () => () => undefined,
      },
    },
    documents,
    files,
    export: {
      ...base.export,
      document: (request) => call('export_document', { request }),
      website: (request) => call('export_website', { request }),
      cancel: (jobId) => call<boolean>('cancel_export', { jobId }),
      onProgress: (cb) => subscribe<ExportProgress>(EVENT_EXPORT_PROGRESS, cb),
    },
    assets: {
      tree: () => call('asset_tree'),
      query: (query) => call('asset_query', { query }),
      mkdir: (path) => call('asset_mkdir', { path }),
      rename: (path, newName) => call('asset_rename', { path, newName }),
      move: (path, destFolder) => call('asset_move', { path, destFolder }),
      remove: (path) => call('asset_delete', { path }),
      usage: (path) => call('asset_usage', { path }),
      importFile: (sourcePath, folder) =>
        call('asset_import', { sourcePath, folder: folder ?? null }),
      read: async (path) => toBuffer(await call<ArrayBuffer | number[]>('asset_read', { path })),
      thumbnail: async (path) =>
        toBuffer(await call<ArrayBuffer | number[]>('asset_thumbnail', { path })),
      absPath: (path) => call('asset_abs_path', { path }),
      pickFiles: () => call('asset_pick_files'),
      onFilesDropped: (cb) => {
        const pending = getCurrentWindow().onDragDropEvent((event) => {
          if (event.payload.type === 'drop') cb(event.payload.paths);
        });
        return () => void pending.then((off) => off());
      },
    },
    video: {
      list: () => call('video_list'),
      get: (id) => call('video_get', { id }),
      save: (project) => call('video_save', { project }),
      snapshot: (id) => call('video_snapshot', { id }),
      saveIf: (project, baseRevision) => call('video_save_if', { project, baseRevision }),
      remove: (id) => call('video_remove', { id }),
      create: (name) => call('video_new', { name }),
      rename: (id, name) => call('video_rename', { id, name }),
      duplicate: (id) => call('video_duplicate', { id }),
      clipFrames: (assetPath, start, fps, count, maxSide) =>
        call('video_clip_frames', { assetPath, start, fps, count, maxSide }),
      probe: (assetPath) => call('video_probe', { assetPath }),
      exportBundle: (id, suggestedName) => call('video_export_bundle', { id, suggestedName }),
      importBundle: () => call('video_import_bundle'),
      readClipFrame: async (key, index) =>
        toBuffer(await call<ArrayBuffer | number[]>('video_read_clip_frame', { key, index })),
      setActive: (id) => call('video_set_active', { id }),
      importAsset: (id, sourcePath) => call('video_import_asset', { id, sourcePath }),
      readAsset: async (id, file) =>
        toBuffer(await call<ArrayBuffer | number[]>('video_read_asset', { id, file })),
      exportBegin: (request) => call('video_export_begin', { request }),
      // Raw body (not JSON): a frame is up to a few MB and the job id travels in a header.
      exportFrame: (jobId, bytes) =>
        invoke<void>('video_export_frame', bytes, { headers: { 'x-job-id': jobId } }).catch(
          rethrow,
        ),
      exportFinish: (jobId, waitedMs) =>
        call('video_export_finish', { jobId, startedMs: waitedMs }),
      exportAbort: (jobId) => call('video_export_abort', { jobId }),
      takeExport: (id) => call('video_take_export', { id }),
      onChanged: (cb) => subscribe<{ id: string }>(EVENT_VIDEO_CHANGED, cb),
    },
    imaging: {
      chromaKey: (request) => call<ChromaKeyResponse>('chroma_key_image', { request }),
      process: (request) => call<ProcessImageResponse>('process_image', { request }),
    },
    glossary: {
      search: (query, domain, category, limit) =>
        call('glossary_search', {
          query,
          domain: domain ?? null,
          category: category ?? null,
          limit: limit ?? null,
        }),
      get: (ids) => call('glossary_get', { ids }),
      list: (domain) => call('glossary_list', { domain: domain ?? null }),
    },
    plugins: {
      list: () => call<PluginStatus[]>('list_plugins'),
      install: (pluginId, includeOptional) =>
        call<PluginStatus>('install_plugin', { pluginId, includeOptional }),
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
      ui: async (action, arg) => {
        try {
          await call('browser_ui', { action, arg: arg ?? null });
          return null;
        } catch (e) {
          return e instanceof Error ? e.message : String(e);
        }
      },
      importCapture: (request) => call('import_capture_to_canvas', { request }),
      onState: (cb) => subscribe(EVENT_BROWSER_STATE, cb),
    },
    updater: { check: () => call<UpdateStatus>('check_for_updates') },
    agent,
    window: {
      minimize: () => currentWindow().minimize(),
      toggleMaximize: () => currentWindow().toggleMaximize(),
      close: () => currentWindow().close(),
      isMaximized: () => currentWindow().isMaximized(),
      startDragging: () => currentWindow().startDragging(),
      zoomSettings: () => call('webview_zoom_settings'),
      setZoomOptions: (options) => call('set_webview_zoom_options', { options }),
      onResized: (cb) => {
        const stop = currentWindow().onResized(() => cb());
        return () => {
          void stop.then((unlisten) => unlisten());
        };
      },
    },
  };
}
