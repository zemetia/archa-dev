import type {
  AgentRunRequest,
  BrowserStatus,
  ExportProgress,
  Id,
  UpdateStatus,
} from '@archa/bindings';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { PlatformAdapter, Unsubscribe } from './adapter';
import { PlatformError } from './errors';
import { unsupportedAdapter } from './unsupported';

/** Event names emitted by `apps/desktop/src/events.rs`. Keep in sync. */
const EVENT_DOCUMENT_CHANGED = 'document:changed';
const EVENT_EXPORT_PROGRESS = 'export:progress';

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
  return {
    ...base,
    documents: {
      list: () => call('list_documents'),
      create: (title) => call('create_document', { title }),
      get: (id) => call('get_document', { id }),
      delete: (id) => call('delete_document', { id }),
      open: (reference) => call('open_document', { reference }),
      save: (doc, path) => call('save_document', { doc, path }),
      getState: (doc) => call('get_state', { doc }),
      listProjectFiles: (folder) => call('list_project_files', { folder }),
      readAsset: (doc, src) => call<ArrayBuffer>('read_asset', { doc, src }),
      onChanged: (cb) => subscribe<Id>(EVENT_DOCUMENT_CHANGED, cb),
    },
    files: {
      ...base.files,
      saveDialog: (suggestedName) => call<string | null>('save_dialog', { suggestedName }),
    },
    export: {
      ...base.export,
      document: (request) => call('export_document', { request }),
      cancel: (jobId) => call<boolean>('cancel_export', { jobId }),
      onProgress: (cb) => subscribe<ExportProgress>(EVENT_EXPORT_PROGRESS, cb),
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
    agent: { run: (request: AgentRunRequest) => call<string>('run_agent', { request }) },
  };
}
