import type { Document, DocumentSummary } from '@archa/bindings';
import { applyOps, ArchaDocument, runLayout } from '@archa/core';
import { exportWebsite } from '@archa/formats';
import type {
  AccountsOverview,
  AgentClient,
  AgentModel,
  AppInfo,
  DocSummary,
  Message,
  ModelCatalog,
  ProjectFile,
  TrailStep,
} from '@archa/protocol';
import type { DocumentData, Op } from '@archa/schema';
import type { AgentApi, DocumentChangedPayload, DocumentsApi } from '../adapter';
import { createAssetPather } from './website-assets';
import { projectOfDoc, projectOfPath, tagDocProject } from './project-scope';
import type { CoreTransport } from './bridge';
import { createStubCore, STUB_ACCOUNTS, STUB_INFO } from './stub-core';
import { type ChatRun, createChatRuns, runAuthor } from './chat-runs';
import { createChatQueue, type TurnEnd } from './chat-queue';
import { createToolSteps } from './tool-steps';
import { startTrailStep, trailStepsFromDiff, trailStepsFromOps } from './trail-synth';

interface LocalSlot {
  doc: ArchaDocument;
  summary: DocumentSummary;
  dirty: boolean;
  /**
   * Last known backend (Rust) revision returned by a synchronous mutation (`applyOps`/`undo`/`redo`)
   * or a verified sequential delta. Reset to `null` on fallback full-fetch because `Document` has no
   * revision field, preventing a late event `N` from making `N+1` double-apply.
   */
  backendRevision: number | null;
  /**
   * Number of echoed `document:changed` events expected from this window's own in-flight mutations
   * (or ID-only mutations like `rename`). Limitation: a counter cannot distinguish an interleaved
   * external event from an echo before the mutation's RPC returns.
   */
  suppressEcho: number;
  /** Known echoed backend revisions received from this window's mutations (preferred over counter). */
  suppressedRevisions: Set<number>;
}

const folderKey = (p: string | null): string | null =>
  p ? p.replace(/\//g, '\\').replace(/\\+$/, '').toLowerCase() : null;
const sameFolder = (a: string | null, b: string | null): boolean => folderKey(a) === folderKey(b);

function toDocSummary(summary: DocumentSummary, revision: number, dirty: boolean): DocSummary {
  return {
    id: summary.id,
    name: summary.name,
    filePath: summary.path,
    dataDir: '',
    assetDir: '',
    dirty,
    revision,
    project: projectOfDoc(summary.id, summary.path),
  };
}

export interface DetectedAdapter {
  id: string;
  available: boolean;
  bin?: string | null;
  version?: string | null;
  error?: string | null;
}

/** Validates the `list_agent_adapters` payload (Rust `AdapterInfo`) into a map by adapter id. */
export function parseAdapters(raw: unknown): Map<string, DetectedAdapter> {
  const out = new Map<string, DetectedAdapter>();
  if (!Array.isArray(raw)) return out;
  for (const r of raw) {
    if (!r || typeof r !== 'object') continue;
    const o = r as Record<string, unknown>;
    if (typeof o.id !== 'string') continue;
    out.set(o.id, {
      id: o.id,
      available: o.available === true,
      bin: typeof o.bin === 'string' ? o.bin : null,
      version: typeof o.version === 'string' ? o.version : null,
      error: typeof o.error === 'string' ? o.error : null,
    });
  }
  return out;
}

const str = (v: unknown): string | undefined => (typeof v === 'string' && v ? v : undefined);

function parseModel(raw: unknown, agent: string): AgentModel | null {
  if (!raw || typeof raw !== 'object') return null;
  const o = raw as Record<string, unknown>;
  const id = str(o.id);
  if (!id) return null;
  const levels = Array.isArray(o.effortLevels)
    ? o.effortLevels.filter((l): l is string => typeof l === 'string')
    : [];
  const minCliVersion = str(o.minCliVersion);
  const description = str(o.description);
  const defaultEffort = str(o.defaultEffort);
  return {
    id,
    label: str(o.label) ?? id,
    agent: str(o.agent) ?? agent,
    group: o.group === 'more' ? 'more' : 'main',
    needsUpdate: o.needsUpdate === true,
    effortLevels: levels,
    fastMode: o.fastMode === true,
    ...(description ? { description } : {}),
    ...(minCliVersion ? { minCliVersion } : {}),
    ...(defaultEffort && levels.includes(defaultEffort) ? { defaultEffort } : {}),
  };
}

/** Validates the `agent_model_catalog` payload (Rust `ModelCatalog`); malformed input becomes an empty fallback. */
export function parseModelCatalog(raw: unknown, agent: string): ModelCatalog {
  const o = raw && typeof raw === 'object' ? (raw as Record<string, unknown>) : {};
  const models = (Array.isArray(o.models) ? o.models : [])
    .map((m) => parseModel(m, agent))
    .filter((m): m is AgentModel => m !== null);
  const cliVersion = str(o.cliVersion);
  const updateCommand = str(o.updateCommand);
  const note = str(o.note);
  return {
    agent: str(o.agent) ?? agent,
    installed: o.installed === true,
    source: o.source === 'cli' ? 'cli' : 'fallback',
    models,
    ...(cliVersion ? { cliVersion } : {}),
    ...(updateCommand ? { updateCommand } : {}),
    ...(typeof o.fetchedAtMs === 'number' ? { fetchedAtMs: o.fetchedAtMs } : {}),
    ...(typeof o.staleAtMs === 'number' ? { staleAtMs: o.staleAtMs } : {}),
    stale: o.stale === true,
    ...(note ? { note } : {}),
  };
}

function toAgentClients(count: number): AgentClient[] {
  const n = Math.max(0, Math.floor(count));
  const now = Date.now();
  return Array.from({ length: n }, (_, i) => ({
    id: `mcp-agent-${i + 1}`,
    name: n === 1 ? 'MCP Agent' : `MCP Agent ${i + 1}`,
    kind: 'mcp' as const,
    connectedAt: now,
  }));
}

/**
 * TAURI-PORT: Stage 2 `CoreTransport` backed by `@archa/platform`'s Rust `archa-api` commands and
 * `document:changed` / `agents:changed` events. Unmigrated RPC methods (chat, providers, settings, etc.)
 * fall through to `createStubCore()` so the copied Electron 1.20.0 UI remains fully usable.
 */
export function createTauriCore(
  docsApi: DocumentsApi,
  agentApi: AgentApi,
  /** The folder this window works in; null for the general window. */
  windowProject: string | null = null,
): CoreTransport {
  const fallback = createStubCore();
  const subs: Array<(msg: Message) => void> = [];
  const slots = new Map<string, LocalSlot>();
  let latestSummaries: DocumentSummary[] = [];
  let cachedAgents: AgentClient[] = [];
  let activeDocId: string | null = null;
  let closedIds = new Set<string>();
  let txnSeq = 1;
  let msgSeq = 1;
  let subscribed = false;
  const chatRuns = createChatRuns();
  const toolSteps = createToolSteps();
  const chatQueue = createChatQueue<SendParams>();

  /**
   * Shows where an agent just worked. The run named by `origin` owns the change; when the change
   * carries no origin it belongs to the only run on that document, or (unknown) to all of them.
   */
  const emitTrail = (docId: string, steps: TrailStep[], origin?: string) => {
    if (steps.length === 0) return;
    const docRuns = chatRuns.forDoc(docId);
    const owner = origin ? docRuns.filter((r) => r.runId === origin) : [];
    const runs = owner.length > 0 ? owner : docRuns;
    if (runs.length === 0) {
      emitEvent('agent.trail', { docId, author: { kind: 'agent', id: 'mcp:external', name: 'MCP' }, steps });
      return;
    }
    for (const r of runs) {
      emitEvent('agent.trail', { docId, author: runAuthor(r), runId: r.runId, threadId: r.threadId, steps });
    }
  };

  /** What `run_agent_cli` reports when a turn ends. */
  interface RunOutcome {
    failed?: boolean;
    timedOut?: boolean;
    stopped?: boolean;
    stderr?: string;
    finalText?: string;
    exitCode?: number | null;
  }

  /** Ends a run in the chat: error text if it failed, a marker if it was stopped, then idle. */
  const settleRun = (run: ChatRun, outcome: RunOutcome) => {
    const { runId, docId, threadId, agent, persona, startedAt } = run;
    toolSteps.clearRun(runId);
    const stopped = Boolean(outcome.stopped) || Boolean(run.stopping);
    const failed = !stopped && Boolean(outcome.failed || outcome.timedOut);
    const note = (role: 'error' | 'status', text: string) =>
      emitChat({ id: `${role}-${msgSeq++}`, docId, runId, threadId, ts: Date.now(), role, agent, persona, text });
    if (stopped) {
      note('status', 'Stopped');
    } else if (failed && !run.sawError) {
      note(
        'error',
        outcome.stderr?.trim() ||
          outcome.finalText?.trim() ||
          (outcome.timedOut
            ? 'Agent run timed out'
            : `Agent run failed${typeof outcome.exitCode === 'number' ? ` (exit code ${outcome.exitCode})` : ''}`),
      );
    }
    emitEvent('agent.done', { docId, author: runAuthor(run), runId, threadId });
    emitEvent('chat.run', {
      runId,
      docId,
      threadId,
      agent,
      persona,
      status: stopped ? 'stopped' : failed ? 'failed' : 'finished',
      startedAt,
    });
    chatRuns.finish(runId);
    const end: TurnEnd = stopped ? 'stopped' : failed ? 'failed' : 'finished';
    const next = chatQueue.settled(threadId, end);
    emitQueue(docId, threadId);
    if (next) startTurn({ ...next.params, prompt: next.text });
  };

  /** Tells the UI what waits in a conversation (and whether the queue is paused). */
  const emitQueue = (docId: string, threadId: string) => {
    const { items, paused } = chatQueue.view(threadId);
    emitEvent('chat.queue', { docId, threadId, items, paused });
  };

  const emit = (msg: Message) => {
    queueMicrotask(() => {
      for (const cb of subs) cb(msg);
    });
  };
  const emitEvent = (event: string, data: unknown) => emit({ t: 'evt', event, data });
  /** Shows a chat message and saves it, so the conversation can be reopened from history later. */
  const emitChat = (msg: { docId: string; [key: string]: unknown }) => {
    emitEvent('chat.message', msg);
    void Promise.resolve()
      .then(() => agentApi.chatAppend(msg.docId, msg))
      .catch(() => {
        /* history is best-effort: a failed save must not break the live chat */
      });
  };

  const buildSummaries = (): DocSummary[] => {
    const out: DocSummary[] = [];
    const seen = new Set<string>();
    for (const s of latestSummaries) {
      if (closedIds.has(s.id)) continue;
      seen.add(s.id);
      const slot = slots.get(s.id);
      out.push(toDocSummary(s, slot ? slot.doc.revision : 0, slot ? slot.dirty : s.dirty));
    }
    for (const [id, slot] of slots) {
      if (seen.has(id) || closedIds.has(id)) continue;
      out.push(toDocSummary(slot.summary, slot.doc.revision, slot.dirty));
    }
    return out;
  };

  const cacheDocument = (
    doc: Document,
    summary: DocumentSummary,
    bumpForResync = false,
    backendRevision: number | null = null,
  ): LocalSlot => {
    const existing = slots.get(summary.id);
    const nextRev = bumpForResync && existing ? existing.doc.revision + 2 : (existing?.doc.revision ?? 0);
    // Rust `Document` matches Electron `DocumentData` JSON shape (flat `nodes` map, `meta`, `pages`, `variables`, `comments`).
    const parsed = new ArchaDocument(doc as unknown as DocumentData, nextRev);
    try {
      runLayout(parsed);
    } catch {
      // Keep document loadable even if a legacy node has unexpected layout fields.
    }
    const slot: LocalSlot = {
      doc: parsed,
      summary,
      dirty: summary.dirty,
      backendRevision: backendRevision ?? (bumpForResync ? null : (existing?.backendRevision ?? null)),
      suppressEcho: existing && !bumpForResync ? existing.suppressEcho : 0,
      suppressedRevisions: existing && !bumpForResync ? existing.suppressedRevisions : new Set<number>(),
    };
    slots.set(summary.id, slot);
    return slot;
  };

  const refreshList = async (): Promise<DocSummary[]> => {
    latestSummaries = await docsApi.list();
    return buildSummaries();
  };

  const ensureSubscriptions = () => {
    if (subscribed) return;
    subscribed = true;

    docsApi.onChanged((changedId, delta?: DocumentChangedPayload) => {
      void (async () => {
        try {
          const existing = slots.get(changedId);
          if (existing) {
            if (typeof delta?.revision === 'number') {
              if (existing.suppressedRevisions.has(delta.revision)) {
                existing.suppressedRevisions.delete(delta.revision);
                existing.backendRevision = delta.revision;
                return;
              }
            } else if (existing.suppressedRevisions.size > 0) {
              const oldest = existing.suppressedRevisions.values().next().value;
              if (oldest !== undefined) existing.suppressedRevisions.delete(oldest);
              return;
            }
            if (existing.suppressEcho > 0) {
              existing.suppressEcho -= 1;
              if (typeof delta?.revision === 'number') {
                existing.backendRevision = delta.revision;
              }
              return;
            }
          }

          // Fast path: apply sequential delta ops without refetching the full document over IPC.
          if (
            existing &&
            !closedIds.has(changedId) &&
            typeof delta?.revision === 'number' &&
            Array.isArray(delta.ops)
          ) {
            if (existing.backendRevision !== null && delta.revision <= existing.backendRevision) {
              // Duplicate or late out-of-order event: ignore instead of re-applying or rewinding.
              return;
            }
            if (
              existing.backendRevision !== null &&
              delta.revision === existing.backendRevision + 1
            ) {
              try {
                const deletedBounds = new Map<string, { x: number; y: number; width: number; height: number; name: string }>();
                for (const op of delta.ops as Op[]) {
                  if (op.op === 'delete') {
                    const n = existing.doc.get(op.id);
                    if (n) {
                      try {
                        const b = existing.doc.worldBounds(op.id);
                        deletedBounds.set(op.id, { ...b, name: n.name || n.type });
                      } catch {
                        deletedBounds.set(op.id, { x: n.x, y: n.y, width: n.width, height: n.height, name: n.name || n.type });
                      }
                    }
                  }
                }
                const { touched } = applyOps(existing.doc, delta.ops as Op[]);
                existing.backendRevision = delta.revision;
                existing.dirty = delta.dirty ?? true;
                existing.doc.revision += 1;
                latestSummaries = latestSummaries.map((s) =>
                  s.id === changedId ? { ...s, dirty: existing.dirty } : s,
                );
                if (activeDocId === changedId) {
                  emitEvent('doc.applied', {
                    docId: changedId,
                    revision: existing.doc.revision,
                    txnId: `tauri-delta-${txnSeq++}`,
                    author: { kind: 'agent', id: 'mcp', name: 'MCP' },
                    label: 'External update',
                    ops: delta.ops,
                    touched: Array.isArray(delta.touched) ? delta.touched : [...touched],
                  });
                  const steps = trailStepsFromOps(existing.doc, delta.ops as Op[], deletedBounds);
                  if (steps.length > 0) {
                    emitTrail(changedId, steps, delta.origin);
                  }
                }
                emitEvent('workspace.changed', buildSummaries());
                return;
              } catch {
                // Fall through to full resync if applying the delta fails.
              }
            }
          }

          // Fallback path: non-sequential revision, missing ops, or failed delta apply.
          // Do NOT trust `delta.revision` here because `docsApi.get` returns no revision and a late
          // event `N` would otherwise let `N+1` pass the `+1` check and apply ops twice.
          const list = await refreshList();
          const summary = latestSummaries.find((s) => s.id === changedId);
          if (summary && !closedIds.has(changedId)) {
            const fresh = await docsApi.get(changedId);
            const prevSlot = slots.get(changedId);
            const before = prevSlot?.doc;
            const slot = cacheDocument(fresh, summary, Boolean(prevSlot), null);
            if (activeDocId === changedId) {
              emitEvent('doc.applied', {
                docId: changedId,
                revision: slot.doc.revision,
                txnId: `tauri-sync-${txnSeq++}`,
                author: { kind: 'agent', id: 'mcp', name: 'MCP' },
                label: 'External update',
                ops: [],
                touched: [],
              });
              // Without ops, compare before/after so the agent's cursor still travels to what changed.
              if (before) emitTrail(changedId, trailStepsFromDiff(before, slot.doc), delta?.origin);
            }
          }
          emitEvent('workspace.changed', list);
        } catch {
          // Ignore transient refresh errors when a document is deleted or closed mid-event.
        }
      })();
    });

    agentApi.onChanged((count) => {
      cachedAgents = toAgentClients(count);
      emitEvent('agents.changed', cachedAgents);
    });

    agentApi.onEvent((raw) => {
      if (!raw || typeof raw !== 'object') return;
      const ev = raw as {
        runId?: string;
        kind?: string;
        text?: string;
        detail?: string;
        callId?: string;
        failed?: boolean;
        ms?: number;
        meta?: { why?: string; phase?: string; step?: number; plan?: string[] };
      };
      const run = chatRuns.resolve(ev.runId);
      if (run?.stopping) return;
      if (!run) {
        if (!ev.runId && chatRuns.list().length > 1) {
          console.warn('[tauri-core] dropping agent event without runId while multiple runs are active', {
            activeRuns: chatRuns.list().length,
            kind: ev.kind,
          });
        }
        return;
      }
      const ts = Date.now();
      const baseMsg = {
        docId: run.docId,
        runId: run.runId,
        threadId: run.threadId,
        agent: run.agent,
        persona: run.persona,
        ts,
      };
      if (ev.kind === 'thinking') {
        if (!run.thinkingStartedAt) run.thinkingStartedAt = ts;
        emitEvent('chat.thinking', {
          docId: run.docId,
          threadId: run.threadId,
          runId: run.runId,
          text: ev.text ?? '',
          startedAt: run.thinkingStartedAt,
        });
      } else if (ev.kind === 'thought') {
        run.thinkingStartedAt = undefined;
        emitChat({
          ...baseMsg,
          id: `thought-${msgSeq++}`,
          role: 'thinking',
          text: ev.text ?? '',
          elapsedMs: ev.ms,
        });
      } else if (ev.kind === 'delta') {
        emitEvent('chat.delta', {
          docId: run.docId,
          threadId: run.threadId,
          runId: run.runId,
          agent: run.agent,
          text: ev.text ?? '',
        });
      } else if (ev.kind === 'text' || ev.kind === 'final') {
        const key = (ev.text ?? '').trim();
        if (ev.kind === 'final' && run.lastShownText === key) return;
        run.lastShownText = key;
        emitChat({
          ...baseMsg,
          id: `agent-${msgSeq++}`,
          role: 'agent',
          text: ev.text ?? '',
        });
      } else if (ev.kind === 'tool') {
        run.lastShownText = undefined;
        toolSteps.start(run.runId, ev.callId, { text: ev.text ?? '', detail: ev.detail, meta: ev.meta });
        emitChat({
          ...baseMsg,
          id: ev.callId ? `tool-${ev.callId}` : `tool-${msgSeq++}`,
          role: 'tool',
          text: ev.text ?? '',
          detail: ev.detail,
          callId: ev.callId,
          ...(ev.meta ? ev.meta : {}),
        });
      } else if (ev.kind === 'result' && ev.callId) {
        emitChat({
          ...baseMsg,
          id: `tool-${ev.callId}`,
          role: 'tool',
          text: ev.text ?? '',
          callId: ev.callId,
          ...toolSteps.finish(run.runId, ev.callId, { result: ev.text ?? '', failed: Boolean(ev.failed) }),
        });
      } else if (ev.kind === 'error') {
        run.sawError = true;
        emitChat({
          ...baseMsg,
          id: `err-${msgSeq++}`,
          role: 'error',
          text: ev.text ?? 'Agent error',
        });
      }
    });
  };

  fallback.onMessage((msg) => {
    // Only forward responses/events from the fallback when we delegated to it.
    if (msg.t === 'evt') {
      // Ignore stub workspace.changed events because Tauri owns the workspace list.
      if (msg.event === 'workspace.changed') return;
    }
    emit(msg);
  });

  /** What one `chat.send` needs to start a turn; a queued message keeps it until its turn comes. */
  interface SendImage {
    mime: string;
    data: string;
  }
  interface SendParams {
    docId: string;
    agent: string;
    prompt: string;
    threadId?: string;
    model?: string;
    effort?: string;
    account?: string;
    fastMode: boolean;
    images?: SendImage[];
    thumbs?: string[];
  }
  const parseSend = (params: Record<string, unknown>, fallbackDoc: string | null): SendParams => {
    const text = (v: unknown) => (typeof v === 'string' && v.trim() ? v : undefined);
    const rawImages = Array.isArray(params.images)
      ? (params.images as Array<{ mime?: unknown; data?: unknown; thumb?: unknown }>)
      : [];
    const images: SendImage[] = [];
    const thumbs: string[] = [];
    for (const img of rawImages) {
      if (!img || typeof img !== 'object') continue;
      if (typeof img.mime === 'string' && typeof img.data === 'string' && img.mime.trim() && img.data.trim()) {
        images.push({ mime: img.mime.trim(), data: img.data.trim() });
      }
      if (typeof img.thumb === 'string' && img.thumb) thumbs.push(img.thumb);
    }
    const threadId = text(params.threadId);
    const model = text(params.model);
    const effort = text(params.effort);
    const account = text(params.account);
    return {
      docId: typeof params.docId === 'string' ? params.docId : (fallbackDoc ?? ''),
      agent: typeof params.agent === 'string' ? params.agent : 'claude',
      prompt: String(params.prompt ?? ''),
      fastMode: params.fastMode === true,
      ...(threadId ? { threadId } : {}),
      ...(model ? { model } : {}),
      ...(effort ? { effort } : {}),
      ...(account ? { account } : {}),
      ...(images.length ? { images } : {}),
      ...(thumbs.length ? { thumbs } : {}),
    };
  };
  /** The document each conversation's queue belongs to (for the `chat.queue` event). */
  const chatQueueDocs = new Map<string, string>();
  const emitQueueFor = (threadId: string) => {
    const docId = chatQueueDocs.get(threadId);
    if (docId) emitQueue(docId, threadId);
  };

  /** Starts an agent turn: shows the user's message, announces the run, spawns the CLI. */
  const startTurn = ({
    docId,
    agent: adapter,
    prompt,
    threadId: askedThread,
    model,
    effort,
    account,
    fastMode,
    images,
  }: SendParams) => {
    const run = chatRuns.start({
      docId,
      agent: adapter,
      threadId: askedThread,
    });
    const { runId, threadId, persona, startedAt } = run;
    const userMsg = {
      id: `user-${msgSeq++}`,
      docId,
      runId,
      threadId,
      ts: startedAt,
      role: 'user',
      agent: adapter,
      persona,
      text: prompt,
    };
    const cursorAuthor = runAuthor(run);
    emitChat(userMsg);
    emitEvent('chat.run', { runId, docId, threadId, agent: adapter, persona, status: 'running', startedAt });
    emitEvent('agent.trail', {
      docId,
      author: cursorAuthor,
      runId,
      threadId,
      steps: [startTrailStep(adapter)],
    });
    void agentApi
      .runCli({
        adapter,
        prompt,
        runId,
        ...(model ? { model } : {}),
        ...(effort ? { effort } : {}),
        ...(account ? { accountId: account } : {}),
        ...(fastMode ? { fastMode } : {}),
        ...(docId ? { docId } : {}),
        ...(images?.length ? { images } : {}),
      })
      .then(
        (res) => settleRun(run, (res ?? {}) as RunOutcome),
        (e: unknown) => settleRun(run, { failed: true, stderr: e instanceof Error ? e.message : String(e) }),
      );
    chatQueueDocs.set(threadId, docId);
    return { runId, threadId, persona };
  };

  const handle = async (method: string, params: Record<string, unknown>): Promise<{ handled: boolean; result?: unknown }> => {
    ensureSubscriptions();
    switch (method) {
      case 'workspace.restore': {
        closedIds = new Set();
        latestSummaries = await docsApi.list();
        const own = (list: DocumentSummary[]) =>
          list.filter((s) => sameFolder(projectOfDoc(s.id, s.path), windowProject));
        if (windowProject && own(latestSummaries).length === 0) {
          // A project window starts from the newest design file of its folder, if it has one.
          const files = await docsApi.listProjectFiles(windowProject).catch(() => []);
          const newest = files.find((f) => f.path && projectOfPath(f.path));
          if (newest?.path) {
            const opened = await docsApi.open(newest.path);
            cacheDocument(await docsApi.get(opened.summary.id), opened.summary);
            latestSummaries = await docsApi.list();
          }
        }
        if (own(latestSummaries).length === 0) {
          const created = await docsApi.create('Untitled');
          if (windowProject) tagDocProject(created.meta.id, windowProject);
          latestSummaries = await docsApi.list();
          const summary = latestSummaries.find((s) => s.id === created.meta.id) ?? {
            id: created.meta.id,
            name: created.meta.name,
            source: 'store' as const,
            path: null,
            pages: created.pages.length,
            open: true,
            dirty: false,
            modifiedAt: Math.floor(Date.now() / 1000),
          };
          cacheDocument(created, summary);
          activeDocId = created.meta.id;
        } else {
          const mine = own(latestSummaries);
          const preferred = mine.find((s) => s.open) ?? mine[0];
          activeDocId = preferred ? preferred.id : null;
        }
        return { handled: true, result: { active: activeDocId } };
      }

      case 'workspace.list': {
        const list = await refreshList();
        return { handled: true, result: list };
      }

      case 'doc.new': {
        const rawName = typeof params.name === 'string' ? params.name.trim() : '';
        const title = rawName || 'Untitled';
        const created = await docsApi.create(title);
        if (windowProject) tagDocProject(created.meta.id, windowProject);
        latestSummaries = await docsApi.list();
        const summary = latestSummaries.find((s) => s.id === created.meta.id) ?? {
          id: created.meta.id,
          name: created.meta.name,
          source: 'store' as const,
          path: null,
          pages: created.pages.length,
          open: true,
          dirty: false,
          modifiedAt: Math.floor(Date.now() / 1000),
        };
        closedIds.delete(created.meta.id);
        cacheDocument(created, summary);
        activeDocId = created.meta.id;
        emitEvent('workspace.changed', buildSummaries());
        return { handled: true, result: { docId: created.meta.id } };
      }

      case 'doc.open': {
        const reference = typeof params.path === 'string' ? params.path : '';
        if (!reference) throw new Error('No file path provided');
        const opened = await docsApi.open(reference);
        closedIds.delete(opened.summary.id);
        const doc = await docsApi.get(opened.summary.id);
        latestSummaries = await docsApi.list();
        cacheDocument(doc, opened.summary);
        activeDocId = opened.summary.id;
        emitEvent('workspace.changed', buildSummaries());
        return { handled: true, result: { docId: opened.summary.id } };
      }

      case 'doc.save': {
        const docId = typeof params.docId === 'string' ? params.docId : activeDocId ?? undefined;
        const path = typeof params.path === 'string' ? params.path : undefined;
        const saved = await docsApi.save(docId, path);
        const slot = slots.get(saved.id);
        if (slot) {
          slot.summary = saved;
          slot.dirty = false;
        }
        latestSummaries = await docsApi.list();
        emitEvent('workspace.changed', buildSummaries());
        return { handled: true, result: toDocSummary(saved, slot?.doc.revision ?? 0, false) };
      }

      case 'doc.close': {
        const docId = String(params.docId ?? '');
        if (docId) {
          closedIds.add(docId);
          slots.delete(docId);
          if (activeDocId === docId) activeDocId = null;
          emitEvent('workspace.changed', buildSummaries());
        }
        return { handled: true, result: undefined };
      }

      case 'doc.snapshot': {
        const docId = String(params.docId ?? '');
        let slot = slots.get(docId);
        if (!slot) {
          const doc = await docsApi.get(docId);
          const summary = latestSummaries.find((s) => s.id === docId) ?? {
            id: doc.meta.id,
            name: doc.meta.name,
            source: 'store' as const,
            path: null,
            pages: doc.pages.length,
            open: true,
            dirty: false,
            modifiedAt: Math.floor(Date.now() / 1000),
          };
          slot = cacheDocument(doc, summary);
        }
        activeDocId = docId;
        return { handled: true, result: { data: slot.doc.toData(), revision: slot.doc.revision } };
      }

      case 'doc.apply': {
        const docId = String(params.docId ?? '');
        const slot = slots.get(docId);
        if (!slot) return { handled: false };
        const ops = (Array.isArray(params.ops) ? params.ops : []) as Op[];
        const label = typeof params.label === 'string' ? params.label : 'Edit';
        // Apply locally first for immediate layout/fitGroups/validation, then persist to Rust.
        const { inverse, touched } = applyOps(slot.doc, ops);
        slot.suppressEcho += 1;
        try {
          const res = await docsApi.applyOps(docId, ops);
          slot.dirty = res.dirty;
          slot.backendRevision = res.revision;
          if (slot.suppressEcho > 0) {
            slot.suppressEcho -= 1;
            slot.suppressedRevisions.add(res.revision);
          }
        } catch (err) {
          slot.suppressEcho = Math.max(0, slot.suppressEcho - 1);
          applyOps(slot.doc, inverse);
          throw err;
        }
        slot.doc.revision += 1;
        const txnId = `tauri-txn-${txnSeq++}`;
        emitEvent('doc.applied', {
          docId,
          revision: slot.doc.revision,
          txnId,
          author: { kind: 'human', id: 'local', name: 'Designer' },
          label,
          ops,
          touched: [...touched],
        });
        return { handled: true, result: { revision: slot.doc.revision, txnId } };
      }

      case 'doc.undo': {
        const docId = String(params.docId ?? '');
        const slot = slots.get(docId);
        if (!slot) return { handled: false };
        slot.suppressEcho += 1;
        const res = await docsApi.undo(docId).catch((err) => {
          slot.suppressEcho = Math.max(0, slot.suppressEcho - 1);
          throw err;
        });
        if (!res) {
          slot.suppressEcho = Math.max(0, slot.suppressEcho - 1);
          return { handled: true, result: null };
        }
        const ops = res.ops as Op[];
        const { touched } = applyOps(slot.doc, ops);
        slot.dirty = res.dirty;
        slot.backendRevision = res.revision;
        if (slot.suppressEcho > 0) {
          slot.suppressEcho -= 1;
          slot.suppressedRevisions.add(res.revision);
        }
        slot.doc.revision += 1;
        emitEvent('doc.applied', {
          docId,
          revision: slot.doc.revision,
          txnId: `tauri-txn-${txnSeq++}`,
          author: { kind: 'human', id: 'local', name: 'Designer' },
          label: 'Undo',
          ops,
          touched: [...touched],
        });
        return { handled: true, result: { revision: slot.doc.revision } };
      }

      case 'doc.redo': {
        const docId = String(params.docId ?? '');
        const slot = slots.get(docId);
        if (!slot) return { handled: false };
        slot.suppressEcho += 1;
        const res = await docsApi.redo(docId).catch((err) => {
          slot.suppressEcho = Math.max(0, slot.suppressEcho - 1);
          throw err;
        });
        if (!res) {
          slot.suppressEcho = Math.max(0, slot.suppressEcho - 1);
          return { handled: true, result: null };
        }
        const ops = res.ops as Op[];
        const { touched } = applyOps(slot.doc, ops);
        slot.dirty = res.dirty;
        slot.backendRevision = res.revision;
        if (slot.suppressEcho > 0) {
          slot.suppressEcho -= 1;
          slot.suppressedRevisions.add(res.revision);
        }
        slot.doc.revision += 1;
        emitEvent('doc.applied', {
          docId,
          revision: slot.doc.revision,
          txnId: `tauri-txn-${txnSeq++}`,
          author: { kind: 'human', id: 'local', name: 'Designer' },
          label: 'Redo',
          ops,
          touched: [...touched],
        });
        return { handled: true, result: { revision: slot.doc.revision } };
      }

      case 'doc.rename': {
        const docId = String(params.docId ?? '');
        const slot = slots.get(docId);
        if (!slot) return { handled: false };
        const nextName = String(params.name ?? slot.doc.meta.name);
        slot.suppressEcho += 1;
        const summary = await docsApi.rename(docId, nextName).catch((err) => {
          slot.suppressEcho = Math.max(0, slot.suppressEcho - 1);
          throw err;
        });
        slot.doc.meta.name = summary.name;
        slot.summary = summary;
        slot.dirty = summary.dirty;
        latestSummaries = await docsApi.list();
        emitEvent('workspace.changed', buildSummaries());
        return { handled: true, result: undefined };
      }

      case 'project.files': {
        const folder = typeof params.project === 'string' ? params.project : '';
        if (!folder) return { handled: true, result: [] satisfies ProjectFile[] };
        const rows = await docsApi.listProjectFiles(folder);
        const files: ProjectFile[] = rows.map((r) => ({
          path: r.path ?? '',
          name: r.name,
          modifiedAt: r.modifiedAt * 1000,
          docId: r.open ? r.id : null,
        }));
        return { handled: true, result: files };
      }

      case 'agents.list': {
        try {
          const status = await agentApi.getIpcStatus();
          cachedAgents = toAgentClients(status.connectedAgents);
        } catch {
          cachedAgents = [];
        }
        return { handled: true, result: cachedAgents };
      }

      case 'agents.models': {
        const agentId = typeof params.agent === 'string' ? params.agent : String(params.agentId ?? 'claude');
        const refresh = params.refresh === true;
        const catalog = parseModelCatalog(await agentApi.listModels(agentId, refresh), agentId);
        return { handled: true, result: catalog };
      }

      case 'providers.overview': {
        return { handled: true, result: await agentApi.providersOverview() };
      }

      case 'providers.setKey': {
        const provider = String(params.provider ?? '');
        const key = typeof params.key === 'string' ? params.key : null;
        return { handled: true, result: await agentApi.providersSetKey(provider, key) };
      }

      case 'providers.select': {
        const capability = String(params.capability ?? 'llm');
        const provider = typeof params.provider === 'string' ? params.provider : null;
        const model = typeof params.model === 'string' ? params.model : null;
        return { handled: true, result: await agentApi.providersSelect(capability, provider, model) };
      }

      case 'providers.models': {
        const provider = String(params.provider ?? '');
        const capability = String(params.capability ?? 'llm');
        const refresh = Boolean(params.refresh);
        return { handled: true, result: await agentApi.providersModels(provider, capability, refresh) };
      }

      case 'providers.test': {
        const provider = String(params.provider ?? '');
        const key = typeof params.key === 'string' ? params.key : undefined;
        const capability = typeof params.capability === 'string' ? params.capability : undefined;
        const model = typeof params.model === 'string' ? params.model : undefined;
        return { handled: true, result: await agentApi.providersTest(provider, key, capability, model) };
      }

      case 'ai.complete': {
        return { handled: true, result: await agentApi.aiComplete(params) };
      }

      case 'ai.decide': {
        return { handled: true, result: await agentApi.aiDecide(params) };
      }

      case 'chat.list': {
        const docId = typeof params.docId === 'string' ? params.docId : activeDocId ?? '';
        const history = await agentApi.chatList(docId);
        if (Array.isArray(history)) {
          for (const m of history as Array<{ threadId?: string; runId?: string; persona?: string }>) {
            chatRuns.adopt(m.threadId ?? m.runId ?? '', m.persona);
          }
        }
        return { handled: true, result: history };
      }

      case 'chat.runs': {
        return {
          handled: true,
          result: chatRuns.list().map((r) => ({
            runId: r.runId,
            docId: r.docId,
            threadId: r.threadId,
            agent: r.agent,
            persona: r.persona,
            status: 'running' as const,
            startedAt: r.startedAt,
          })),
        };
      }

      case 'chat.warm': {
        // Nothing to pre-start here; the composer only needs a thread id that is its own.
        const reserved = chatRuns.reserve(typeof params.threadId === 'string' ? params.threadId : undefined);
        return { handled: true, result: { threadId: reserved.threadId, warm: false } };
      }

      case 'chat.stop': {
        const runId = String(params.runId ?? '');
        // Only this run: the others keep working. Its process tree dies in Rust; the run
        // then ends through the `runCli` promise below like any other outcome.
        if (chatRuns.beginStop(runId)) await agentApi.stopRun(runId);
        return { handled: true, result: undefined };
      }

      case 'chat.send': {
        const send = parseSend(params, activeDocId);
        const busy = send.threadId ? chatRuns.forThread(send.threadId) : [];
        if (busy.length === 0 || !send.threadId) {
          const { runId, threadId, persona } = startTurn(send);
          return { handled: true, result: { runId, threadId, persona } };
        }
        const threadId = send.threadId;
        const persona = busy[0]?.persona ?? '';
        if (params.now === true) {
          // Send now: the running turn is stopped cleanly and this message takes over.
          chatQueue.handOff(threadId, send.prompt, send);
          for (const r of busy) if (chatRuns.beginStop(r.runId)) await agentApi.stopRun(r.runId);
        } else {
          chatQueue.enqueue(threadId, send.prompt, send, send.thumbs);
          emitQueue(send.docId, threadId);
        }
        return { handled: true, result: { runId: '', threadId, persona, queued: true } };
      }

      case 'chat.queued':
        return { handled: true, result: chatQueue.view(String(params.threadId ?? '')).items };

      case 'chat.unqueue':
      case 'chat.editQueued':
      case 'chat.sendQueued': {
        const threadId = String(params.threadId ?? '');
        const id = String(params.id ?? '');
        if (method === 'chat.unqueue') chatQueue.remove(threadId, id);
        else if (method === 'chat.editQueued') chatQueue.edit(threadId, id, String(params.text ?? ''));
        else {
          const item = chatQueue.sendNow(threadId, id);
          const busy = chatRuns.forThread(threadId);
          if (item && busy.length === 0) startTurn({ ...item.params, prompt: item.text });
          else for (const r of busy) if (chatRuns.beginStop(r.runId)) await agentApi.stopRun(r.runId);
        }
        emitQueueFor(threadId);
        return { handled: true, result: undefined };
      }

      case 'chat.resumeQueue':
      case 'chat.clearQueue': {
        const threadId = String(params.threadId ?? '');
        const docId = chatQueueDocs.get(threadId);
        if (method === 'chat.clearQueue') chatQueue.clear(threadId);
        else if (chatRuns.forThread(threadId).length === 0) {
          const next = chatQueue.resume(threadId);
          if (next) startTurn({ ...next.params, prompt: next.text });
        }
        if (docId) emitQueue(docId, threadId);
        return { handled: true, result: undefined };
      }

      case 'chat.deleteThread': {
        const docId = typeof params.docId === 'string' ? params.docId : activeDocId ?? '';
        const threadId = String(params.threadId ?? '');
        await agentApi.chatDeleteThread(docId, threadId);
        return { handled: true, result: undefined };
      }

      case 'memory.list': {
        const scope = typeof params.scope === 'string' ? params.scope : undefined;
        return { handled: true, result: await agentApi.memoryList(scope) };
      }

      case 'memory.remember': {
        const key = String(params.key ?? '');
        const text = String(params.text ?? '');
        const scope = typeof params.scope === 'string' ? params.scope : undefined;
        return { handled: true, result: await agentApi.memoryRemember(key, text, scope) };
      }

      case 'memory.forget': {
        const key = String(params.key ?? params.id ?? '');
        return { handled: true, result: await agentApi.memoryForget(key) };
      }

      case 'memory.recall': {
        const query = typeof params.query === 'string' ? params.query : undefined;
        const scope = typeof params.scope === 'string' ? params.scope : undefined;
        return { handled: true, result: await agentApi.memoryRecall(query, scope) };
      }

      case 'orchestra.delegate': {
        return { handled: true, result: await agentApi.orchestraDelegate(params) };
      }

      case 'orchestra.tell': {
        const worker = String(params.worker ?? '');
        const message = String(params.message ?? '');
        return { handled: true, result: await agentApi.orchestraTell(worker, message) };
      }

      case 'orchestra.wait': {
        const workers = Array.isArray(params.workers) ? params.workers.map(String) : undefined;
        return { handled: true, result: await agentApi.orchestraWait(workers) };
      }

      case 'orchestra.list': {
        const parentThreadId =
          typeof params.parentThreadId === 'string' ? params.parentThreadId : undefined;
        return { handled: true, result: await agentApi.orchestraList(parentThreadId) };
      }

      case 'export.websiteSource': {
        // v1 builds the pages from the renderer's mirror (full rich text); Rust copies pictures, fetches fonts, writes.
        const docId = String(params.docId ?? activeDocId ?? '');
        const slot = slots.get(docId);
        if (!slot) throw new Error('Document not loaded');
        const nodeIds = Array.isArray(params.nodeIds) ? params.nodeIds.map(String) : [];
        const siteName = typeof params.siteName === 'string' && params.siteName ? params.siteName : slot.doc.meta.name;
        const site = exportWebsite(slot.doc, nodeIds, { siteName, assetPath: createAssetPather() });
        return {
          handled: true,
          result: {
            files: site.files.map((f) => ({ path: f.path, data: String(f.data) })),
            assets: site.assets.map((a) => ({ from: a.src, path: a.path, maxWidth: a.maxWidth, maxHeight: a.maxHeight })),
            fonts: site.fonts,
            googleCss: site.googleCss,
            pages: site.pages,
            docId,
          },
        };
      }

      case 'export.pdfSource': {
        const docId = String(params.docId ?? activeDocId ?? '');
        const slot = slots.get(docId);
        if (!slot) throw new Error('Document not loaded');
        const nodeIds = Array.isArray(params.nodeIds) ? params.nodeIds.map(String) : [];
        const pages = nodeIds
          .map((id) => slot.doc.get(id))
          .filter((n): n is NonNullable<typeof n> => Boolean(n?.visible))
          .map((n) => ({ name: n.name, width: n.width, height: n.height }));
        // Rust renders directly from the document; no HTML blob crosses IPC.
        return { handled: true, result: { html: '', pages } };
      }

      case 'export.pdfEstimate': {
        const docId = String(params.docId ?? activeDocId ?? '');
        const slot = slots.get(docId);
        if (!slot) return { handled: true, result: { images: [], baseBytes: 0, effectArea: 0 } };
        const nodeIds = Array.isArray(params.nodeIds) ? params.nodeIds.map(String) : [];
        let nodes = 0;
        let effectArea = 0;
        const images: Array<{
          key: string;
          box: { w: number; h: number };
          natural: { w: number; h: number };
          fit: 'cover' | 'contain' | 'fill';
          mime: string;
          bytes: number;
          alpha: boolean;
        }> = [];
        const probeDataUrl = (src: string, fallbackW: number, fallbackH: number) => {
          const comma = src.indexOf(';base64,');
          if (!src.startsWith('data:') || comma < 0) {
            return {
              w: Math.max(1, fallbackW),
              h: Math.max(1, fallbackH),
              bytes: 0,
              mime: src.toLowerCase().includes('.png') ? 'image/png' : 'image/jpeg',
              alpha: src.toLowerCase().includes('.png'),
            };
          }
          const mime = src.slice(5, comma) || 'image/jpeg';
          const b64 = src.slice(comma + 8).trim();
          const bytes = Math.floor((b64.length * 3) / 4);
          let w = Math.max(1, fallbackW);
          let h = Math.max(1, fallbackH);
          try {
            // Decode only the header bytes for PNG/JPEG dimensions.
            const bin = atob(b64.slice(0, 64));
            if (mime.includes('png') && bin.length >= 24 && bin.charCodeAt(0) === 0x89) {
              w =
                ((bin.charCodeAt(16) << 24) |
                  (bin.charCodeAt(17) << 16) |
                  (bin.charCodeAt(18) << 8) |
                  bin.charCodeAt(19)) >>>
                0;
              h =
                ((bin.charCodeAt(20) << 24) |
                  (bin.charCodeAt(21) << 16) |
                  (bin.charCodeAt(22) << 8) |
                  bin.charCodeAt(23)) >>>
                0;
            }
          } catch {
            // Keep box dimensions if header cannot be parsed.
          }
          return {
            w: Math.max(1, w),
            h: Math.max(1, h),
            bytes,
            mime,
            alpha: mime.includes('png') || mime.includes('webp'),
          };
        };
        const pushImage = (src: string, boxW: number, boxH: number, fit: string) => {
          const info = probeDataUrl(src, boxW, boxH);
          images.push({
            key: src.length > 160 ? `${src.slice(0, 80)}:${src.slice(-80)}` : src,
            box: { w: Math.max(1, boxW), h: Math.max(1, boxH) },
            natural: { w: info.w, h: info.h },
            fit: fit === 'fit' ? 'contain' : fit === 'fill' ? 'fill' : 'cover',
            mime: info.mime,
            bytes: info.bytes,
            alpha: info.alpha,
          });
        };
        const visit = (id: string) => {
          const n = slot.doc.get(id);
          if (!n?.visible) return;
          nodes += 1;
          if (n.type === 'image') {
            pushImage(n.src, n.width, n.height, n.fit);
          } else if ('fills' in n && Array.isArray(n.fills)) {
            for (const p of n.fills) {
              if (p.visible && p.type === 'image') {
                pushImage(p.src, n.width, n.height, p.fit);
              }
            }
          }
          if ('effects' in n) {
            for (const fx of n.effects) {
              if (fx.visible && fx.type === 'layer-blur' && fx.radius > 0) {
                effectArea += (n.width + 2 * fx.radius) * (n.height + 2 * fx.radius);
              }
            }
          }
          if ('children' in n && Array.isArray(n.children)) {
            for (const childId of n.children) visit(childId);
          }
        };
        for (const id of nodeIds) visit(id);
        return { handled: true, result: { images, baseBytes: nodes * 260, effectArea } };
      }

      case 'skills.list': {
        const docId = typeof params.docId === 'string' ? params.docId : undefined;
        return { handled: true, result: await agentApi.skillsList(docId) };
      }

      case 'skills.read': {
        const id = typeof params.id === 'string' ? params.id : '';
        return { handled: true, result: await agentApi.skillsRead(id) };
      }

      case 'agent.readSkill': {
        const name = typeof params.name === 'string' ? params.name : '';
        const file = typeof params.file === 'string' ? params.file : undefined;
        return { handled: true, result: await agentApi.readSkill(name, file) };
      }

      case 'accounts.overview': {
        const [adapters, rawOverview] = await Promise.all([
          detectAdapters(),
          Promise.resolve()
            .then(() => agentApi.accountsOverview())
            .catch(() => null),
        ]);
        const overview =
          rawOverview && typeof rawOverview === 'object'
            ? (rawOverview as Partial<AccountsOverview>)
            : null;
        const base = STUB_ACCOUNTS;
        const baseClis = Array.isArray(overview?.clis) && overview.clis.length > 0 ? overview.clis : base.clis;
        return {
          handled: true,
          result: {
            clis: baseClis.map((c) => {
              const a = adapters.get(c.id);
              if (!a?.bin) return { ...c, host: c.host ?? { email: '', plan: '', signedIn: false, savedAccountId: null } };
              return {
                ...c,
                bin: a.bin,
                version: a.version ?? c.version ?? null,
                ...(a.error ? { error: a.error } : {}),
                host: c.host ?? { email: '', plan: '', signedIn: false, savedAccountId: null },
              };
            }),
            accounts: Array.isArray(overview?.accounts) ? overview.accounts : [],
            profilesDir: typeof overview?.profilesDir === 'string' ? overview.profilesDir : base.profilesDir,
          } satisfies AccountsOverview,
        };
      }

      case 'accounts.create': {
        const created = await agentApi.accountsCreate(params);
        emitEvent('accounts.changed', {});
        return { handled: true, result: created };
      }

      case 'accounts.update': {
        const updated = await agentApi.accountsUpdate(params);
        emitEvent('accounts.changed', {});
        return { handled: true, result: updated };
      }

      case 'accounts.delete': {
        const id = String(params.id ?? '');
        await agentApi.accountsDelete(id);
        emitEvent('accounts.changed', {});
        return { handled: true, result: undefined };
      }

      case 'accounts.captureHost': {
        const captured = await agentApi.accountsCaptureHost();
        emitEvent('accounts.changed', {});
        return { handled: true, result: captured };
      }

      case 'accounts.useOnHost': {
        const id = String(params.id ?? '');
        await agentApi.accountsUseOnHost(id);
        emitEvent('accounts.changed', {});
        return { handled: true, result: undefined };
      }

      case 'accounts.login.start': {
        const id = String(params.id ?? '');
        const email = typeof params.email === 'string' ? params.email : undefined;
        const st = await agentApi.accountsLoginStart(id, email);
        emitEvent('accounts.changed', {});
        return { handled: true, result: st };
      }

      case 'accounts.login.code': {
        const id = String(params.id ?? '');
        const code = String(params.code ?? '');
        const acc = await agentApi.accountsLoginCode(id, code);
        emitEvent('accounts.changed', {});
        return { handled: true, result: acc };
      }

      case 'accounts.login.cancel': {
        const id = String(params.id ?? '');
        await agentApi.accountsLoginCancel(id);
        emitEvent('accounts.changed', {});
        return { handled: true, result: undefined };
      }

      case 'shell.openExternal': {
        const url = String(params.url ?? '');
        await agentApi.openExternalUrl(url);
        return { handled: true, result: undefined };
      }

      case 'app.info': {
        const adapters = await detectAdapters();
        return {
          handled: true,
          result: {
            ...STUB_INFO,
            agents: STUB_INFO.agents.map((a) => {
              const d = adapters.get(a.id);
              return { ...a, available: Boolean(d?.bin), ...(d?.error ? { error: d.error } : {}) };
            }),
          } satisfies AppInfo,
        };
      }

      default:
        return { handled: false };
    }
  };

  let probing = false;
  /**
   * Runs the slow `--version` probe in the background for CLIs whose version/failure is not known
   * yet, then tells clients to re-read (`accounts.changed`). Never awaited by a request.
   */
  const probeInBackground = (adapters: Map<string, DetectedAdapter>) => {
    const pending = [...adapters.values()].some((a) => a.bin && !a.version && !a.error);
    if (!pending || probing) return;
    probing = true;
    void agentApi
      .probeAdapters()
      .then(() => emitEvent('accounts.changed', {}))
      .catch(() => {})
      .finally(() => {
        probing = false;
      });
  };

  /** Agent CLIs located by Rust (PATH + well-known folders). Instant: it only stats files. */
  const detectAdapters = async (): Promise<Map<string, DetectedAdapter>> => {
    try {
      const adapters = parseAdapters(await agentApi.listAdapters());
      probeInBackground(adapters);
      return adapters;
    } catch {
      return new Map();
    }
  };

  return {
    send(msg: Message) {
      if (msg.t !== 'req') return;
      const params = (msg.params ?? {}) as Record<string, unknown>;
      void handle(msg.method, params).then(
        (res) => {
          if (res.handled) emit({ t: 'res', id: msg.id, ok: true, result: res.result });
          else fallback.send(msg);
        },
        (e: unknown) => {
          const err = e as { code?: string; message?: string };
          emit({
            t: 'res',
            id: msg.id,
            ok: false,
            error: {
              code: err?.code ?? 'TAURI_ERROR',
              message: err?.message ?? String(e),
            },
          });
        },
      );
    },
    onMessage(cb) {
      subs.push(cb);
    },
  };
}
