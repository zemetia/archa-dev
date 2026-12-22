import type { Document, DocumentSummary } from '@archa/bindings';
import { applyOps, ArchaDocument, runLayout } from '@archa/core';
import type { AgentClient, DocSummary, Message, ProjectFile } from '@archa/protocol';
import type { DocumentData, Op } from '@archa/schema';
import type { AgentApi, DocumentsApi } from '../adapter';
import type { CoreTransport } from './bridge';
import { createStubCore } from './stub-core';

interface LocalSlot {
  doc: ArchaDocument;
  summary: DocumentSummary;
  dirty: boolean;
  /** Number of echoed `document:changed` events expected from this window's own mutations. */
  suppressEcho: number;
}

function toDocSummary(summary: DocumentSummary, revision: number, dirty: boolean): DocSummary {
  return {
    id: summary.id,
    name: summary.name,
    filePath: summary.path,
    dataDir: '',
    assetDir: '',
    dirty,
    revision,
    project: null,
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
export function createTauriCore(docsApi: DocumentsApi, agentApi: AgentApi): CoreTransport {
  const fallback = createStubCore();
  const subs: Array<(msg: Message) => void> = [];
  const slots = new Map<string, LocalSlot>();
  let latestSummaries: DocumentSummary[] = [];
  let cachedAgents: AgentClient[] = [];
  let activeDocId: string | null = null;
  let closedIds = new Set<string>();
  let txnSeq = 1;
  let subscribed = false;

  const emit = (msg: Message) => {
    queueMicrotask(() => {
      for (const cb of subs) cb(msg);
    });
  };
  const emitEvent = (event: string, data: unknown) => emit({ t: 'evt', event, data });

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

  const cacheDocument = (doc: Document, summary: DocumentSummary, bumpForResync = false): LocalSlot => {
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
      suppressEcho: existing && !bumpForResync ? existing.suppressEcho : 0,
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

    docsApi.onChanged((changedId) => {
      void (async () => {
        try {
          const existing = slots.get(changedId);
          if (existing && existing.suppressEcho > 0) {
            existing.suppressEcho -= 1;
            return;
          }
          const list = await refreshList();
          const summary = latestSummaries.find((s) => s.id === changedId);
          if (summary && !closedIds.has(changedId)) {
            const fresh = await docsApi.get(changedId);
            const prevSlot = slots.get(changedId);
            const slot = cacheDocument(fresh, summary, Boolean(prevSlot));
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
  };

  fallback.onMessage((msg) => {
    // Only forward responses/events from the fallback when we delegated to it.
    if (msg.t === 'evt') {
      // Ignore stub workspace.changed events because Tauri owns the workspace list.
      if (msg.event === 'workspace.changed') return;
    }
    emit(msg);
  });

  const handle = async (method: string, params: Record<string, unknown>): Promise<{ handled: boolean; result?: unknown }> => {
    ensureSubscriptions();
    switch (method) {
      case 'workspace.restore': {
        closedIds = new Set();
        latestSummaries = await docsApi.list();
        if (latestSummaries.length === 0) {
          const created = await docsApi.create('Untitled');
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
          const preferred = latestSummaries.find((s) => s.open) ?? latestSummaries[0];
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
        const visit = (id: string) => {
          const n = slot.doc.get(id);
          if (!n?.visible) return;
          nodes += 1;
          if (n.type === 'image') {
            images.push({
              key: n.src.slice(0, 120),
              box: { w: Math.max(1, n.width), h: Math.max(1, n.height) },
              natural: { w: Math.max(1, n.width * 2), h: Math.max(1, n.height * 2) },
              fit: n.fit === 'fit' ? 'contain' : n.fit === 'fill' ? 'fill' : 'cover',
              mime: n.src.includes('image/png') ? 'image/png' : 'image/jpeg',
              bytes: n.src.startsWith('data:') ? Math.round((n.src.length * 3) / 4) : 120_000,
              alpha: n.src.includes('image/png'),
            });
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

      default:
        return { handled: false };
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
