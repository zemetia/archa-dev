import { create } from 'zustand';
import { z } from 'zod';
import { updateStateSchema, windowBlockersSchema, type ChatRunEvent, type DocSummary, type UpdateState, type WindowBlockers } from '@archa/protocol';
import { activate, save, useStore } from './store';

/*
 * Renderer side of app updates (blueprint APP_UI/ updates doc). Main owns the state machine; this
 * mirrors it, hides the toast per version, and decides whether a restart may go ahead: unsaved
 * documents are saved first and a running agent is waited for. Never restarts without a click.
 */

type UpdateUi = { state: UpdateState | null; ask: null | 'blocked'; blocked: WindowBlockers[]; waiting: boolean; hidden: string | null };

export const useUpdates = create<UpdateUi>(() => ({ state: null, ask: null, blocked: [], waiting: false, hidden: null }));
const set = useUpdates.setState;

/** What stops a restart in this window: documents with unsaved changes, and chat runs still working. */
export function installBlockers(docs: Pick<DocSummary, 'id' | 'name' | 'dirty'>[], runs: Record<string, Pick<ChatRunEvent, 'status'>>) {
  return {
    unsaved: docs.filter((d) => d.dirty),
    running: Object.values(runs).filter((r) => r.status === 'running').length,
  };
}

/** Answer to main's probe: main merges every window's answer before it restarts. */
function ownBlockers() {
  const { docs, runs } = useStore.getState();
  const b = installBlockers(docs, runs);
  return { unsaved: b.unsaved.map((d) => d.name), running: b.running };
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
  window.archa.update.onProbe(ownBlockers);
}

export async function checkForUpdates() {
  const next = await window.archa.update.check();
  accept(next);
}

let poll: ReturnType<typeof setInterval> | null = null;
const stopPoll = () => { if (poll) clearInterval(poll); poll = null; };

/** Restart & update: main asks every open window first; blocked windows are named in the card. */
export async function requestInstall(quiet = false, force = false) {
  const reply = (await window.archa.update.install(force)) as { installed?: boolean; blocked?: unknown } | null;
  const parsed = z.array(windowBlockersSchema).safeParse(reply?.blocked ?? []);
  const blocked = parsed.success ? parsed.data : [];
  if (reply?.installed || !blocked.length) { stopPoll(); set({ ask: null, blocked: [], waiting: false }); return; }
  if (quiet && blocked.some((w) => w.running > 0)) { set({ blocked }); return; }
  stopPoll();
  set({ ask: 'blocked', blocked, waiting: false, hidden: null });
}

/** Wait for running agents (in any window), then ask again; unsaved work is asked about when they are done. */
export function waitForAgents() {
  set({ ask: null, waiting: true });
  stopPoll();
  poll = setInterval(() => { void requestInstall(true); }, 3000);
}

/** Saves every unsaved document of this window (Save As for untitled ones), then asks again; other windows save their own. */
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
  stopPoll();
  set({ ask: null, waiting: false, hidden: s ? `${s.version}:${s.status}` : null });
}

/** The card shows while a newer version downloads or waits for a restart, until it is dismissed. */
export function updateCardVisible(ui: UpdateUi): boolean {
  const s = ui.state;
  if (!s || (s.status !== 'downloading' && s.status !== 'ready')) return false;
  return ui.hidden !== `${s.version}:${s.status}`;
}
