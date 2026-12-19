import { create } from 'zustand';
import { updateStateSchema, type ChatRunEvent, type DocSummary, type UpdateState } from '@archa/protocol';
import { activate, save, useStore } from './store';

/*
 * Renderer side of app updates (blueprint APP_UI/ updates doc). Main owns the state machine; this
 * mirrors it, hides the toast per version, and decides whether a restart may go ahead: unsaved
 * documents are saved first and a running agent is waited for. Never restarts without a click.
 */

type Ask = null | 'unsaved' | 'agent';
type UpdateUi = { state: UpdateState | null; ask: Ask; waiting: boolean; hidden: string | null };

export const useUpdates = create<UpdateUi>(() => ({ state: null, ask: null, waiting: false, hidden: null }));
const set = useUpdates.setState;

/** What stops a restart right now: documents with unsaved changes, and chat runs still working. */
export function installBlockers(docs: Pick<DocSummary, 'id' | 'name' | 'dirty'>[], runs: Record<string, Pick<ChatRunEvent, 'status'>>) {
  return {
    unsaved: docs.filter((d) => d.dirty),
    running: Object.values(runs).filter((r) => r.status === 'running').length,
  };
}

function accept(raw: unknown) {
  const parsed = updateStateSchema.safeParse(raw);
  if (parsed.success) set({ state: parsed.data });
}

let started = false;
export function initUpdates() {
  if (started || !window.archa?.update) return;
  started = true;
  window.archa.update.onState(accept);
  void window.archa.update.getState().then(accept);
  // "Wait" for a running agent: ask again as soon as the last run ends.
  useStore.subscribe((s, prev) => {
    if (!useUpdates.getState().waiting || s.runs === prev.runs) return;
    if (installBlockers(s.docs, s.runs).running === 0) { set({ waiting: false }); void requestInstall(); }
  });
}

export async function checkForUpdates() {
  const next = await window.archa.update.check();
  accept(next);
}

/** Restart & update: asks first when something would be lost. */
export async function requestInstall() {
  const { docs, runs } = useStore.getState();
  const b = installBlockers(docs, runs);
  if (b.running > 0) { set({ ask: 'agent' }); return; }
  if (b.unsaved.length > 0) { set({ ask: 'unsaved' }); return; }
  set({ ask: null });
  await window.archa.update.install();
}

export function waitForAgents() { set({ ask: null, waiting: true }); }

/** Saves every unsaved document (Save As for untitled ones), then restarts if all of them saved. */
export async function saveAllAndInstall() {
  for (const d of useStore.getState().docs.filter((x) => x.dirty)) {
    await activate(d.id);
    await save();
  }
  await requestInstall();
}

/** "Later": keep the update; it installs when the app quits. */
export function dismissUpdate() {
  const s = useUpdates.getState().state;
  set({ ask: null, waiting: false, hidden: s ? `${s.version}:${s.status}` : null });
}

/** The card shows while a newer version downloads or waits for a restart, until it is dismissed. */
export function updateCardVisible(ui: UpdateUi): boolean {
  const s = ui.state;
  if (!s || (s.status !== 'downloading' && s.status !== 'ready')) return false;
  return ui.hidden !== `${s.version}:${s.status}`;
}
