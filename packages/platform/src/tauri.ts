import { invoke } from '@tauri-apps/api/core';
import type { AgentRunRequest, BrowserStatus, UpdateStatus } from '@archa/bindings';
import type { PlatformAdapter } from './adapter';
import { unsupportedAdapter } from './unsupported';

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
      list: () => invoke('list_documents'),
      create: (title) => invoke('create_document', { title }),
      get: (id) => invoke('get_document', { id }),
      delete: (id) => invoke('delete_document', { id }),
    },
    export: {
      ...base.export,
      document: async (id, format, quality) =>
        new Uint8Array(await invoke<number[]>('export_document', { id, format, quality })),
    },
    browser: {
      ...base.browser,
      getState: () => invoke<BrowserStatus>('browser_status'),
    },
    updater: { check: () => invoke<UpdateStatus>('check_for_updates') },
    agent: { run: (request: AgentRunRequest) => invoke<string>('run_agent', { request }) },
  };
}
