import { applyOps, ArchaDocument } from '@archa/core';
import type {
  AccountsOverview,
  AppInfo,
  AppSettings,
  DocSummary,
  Message,
  ProvidersOverview,
  SkillsOverview,
} from '@archa/protocol';
import type { Op } from '@archa/schema';
import type { CoreTransport } from './bridge';
import { logOnce, notAvailableMessage, type Stage } from './not-available';

interface DocSlot {
  doc: ArchaDocument;
  dirty: boolean;
  undo: Op[][];
  redo: Op[][];
}

const DEFAULT_SETTINGS: AppSettings = { autosave: { enabled: true, seconds: 30 } };

export const STUB_INFO: AppInfo = {
  version: '2.0.0',
  user: 'Designer',
  cliPath: 'archa',
  mcpCommand: ['archa', 'mcp'],
  agents: [
    { id: 'claude', label: 'Claude Code', available: false },
    { id: 'agy', label: 'Antigravity', available: false },
    { id: 'codex', label: 'Codex', available: false },
  ],
};

export const STUB_ACCOUNTS: AccountsOverview = {
  clis: [
    {
      id: 'claude',
      label: 'Claude Code',
      bin: null,
      version: null,
      host: { email: '', plan: '', signedIn: false, savedAccountId: null },
    },
    {
      id: 'agy',
      label: 'Antigravity',
      bin: null,
      version: null,
      host: { email: '', plan: '', signedIn: false, savedAccountId: null },
    },
    {
      id: 'codex',
      label: 'Codex',
      bin: null,
      version: null,
      host: { email: '', plan: '', signedIn: false, savedAccountId: null },
    },
  ],
  accounts: [],
  profilesDir: '~/.archadev/profiles',
};

const STUB_SKILLS: SkillsOverview = {
  skills: [],
  libraryDir: '~/.archadev/skills',
  sources: [],
};

const STUB_PROVIDERS: ProvidersOverview = {
  providers: [
    {
      id: 'openrouter',
      name: 'OpenRouter',
      capabilities: ['llm', 'image', 'decision'],
      keyUrl: 'https://openrouter.ai/keys',
      keyHint: 'sk-or-v1-…',
      envKeys: ['OPENROUTER_API_KEY'],
      hasKey: false,
      keySource: null,
    },
  ],
  settings: {
    llm: { provider: null, model: null },
    image: { provider: null, model: null },
    decision: { provider: null, model: null },
  },
  vault: 'Windows Credential Manager',
};

const STAGE_BY_PREFIX: Array<[string, Stage]> = [
  ['export.pdf', 1],
  ['export.website', 1],
  ['export.', 4],
  ['doc.save', 4],
  ['doc.open', 4],
  ['providers.', 3],
  ['ai.', 3],
  ['chat.', 6],
  ['agent.', 6],
  ['accounts.', 6],
  ['skills.', 6],
  ['memory.', 6],
  ['mcp.', 6],
  ['orchestra.', 6],
  ['library.', 4],
  ['icons.', 4],
];

function stageFor(method: string): Stage {
  for (const [prefix, stage] of STAGE_BY_PREFIX) {
    if (method.startsWith(prefix)) return stage;
  }
  return 6;
}

/**
 * In-memory stub `CoreTransport` for the copied Electron UI before the Tauri RPC / `archa-api` bridge is wired.
 * Supports creating/editing/undoing documents in memory so the canvas, layers, inspector, slides and dialogs
 * load and remain clickable; persistence, export, providers and agent calls reject with `not available yet (stage N)`.
 */
export function createStubCore(): CoreTransport {
  const subs: Array<(msg: Message) => void> = [];
  const emit = (msg: Message) => {
    queueMicrotask(() => {
      for (const cb of subs) cb(msg);
    });
  };
  const emitEvent = (event: string, data: unknown) => emit({ t: 'evt', event, data });

  const initial = ArchaDocument.create('Untitled');
  const docs = new Map<string, DocSlot>([[initial.meta.id, { doc: initial, dirty: false, undo: [], redo: [] }]]);
  let settings: AppSettings = { autosave: { ...DEFAULT_SETTINGS.autosave } };
  let txnSeq = 1;

  const summaries = (): DocSummary[] =>
    [...docs.values()].map(({ doc, dirty }) => ({
      id: doc.meta.id,
      name: doc.meta.name,
      filePath: null,
      dataDir: '',
      assetDir: '',
      dirty,
      revision: doc.revision,
      project: null,
    }));

  const requireSlot = (docId: string): DocSlot => {
    const slot = docs.get(docId);
    if (!slot) throw Object.assign(new Error(`Document "${docId}" not found`), { code: 'NOT_FOUND' });
    return slot;
  };

  const handle = (method: string, params: Record<string, unknown>): unknown => {
    switch (method) {
      case 'workspace.restore':
        return { active: initial.meta.id };
      case 'workspace.list':
        return summaries();
      case 'doc.new': {
        const name = typeof params.name === 'string' && params.name.trim() ? params.name : 'Untitled';
        const doc = ArchaDocument.create(name);
        docs.set(doc.meta.id, { doc, dirty: false, undo: [], redo: [] });
        emitEvent('workspace.changed', summaries());
        return { docId: doc.meta.id };
      }
      case 'doc.rename': {
        const slot = requireSlot(String(params.docId ?? ''));
        slot.doc.meta.name = String(params.name ?? slot.doc.meta.name);
        slot.dirty = true;
        emitEvent('workspace.changed', summaries());
        return undefined;
      }
      case 'doc.close': {
        docs.delete(String(params.docId ?? ''));
        emitEvent('workspace.changed', summaries());
        return undefined;
      }
      case 'doc.snapshot': {
        const slot = requireSlot(String(params.docId ?? ''));
        return { data: slot.doc.toData(), revision: slot.doc.revision };
      }
      case 'doc.apply': {
        const docId = String(params.docId ?? '');
        const slot = requireSlot(docId);
        const ops = (Array.isArray(params.ops) ? params.ops : []) as Op[];
        const label = typeof params.label === 'string' ? params.label : 'Edit';
        const { inverse, touched } = applyOps(slot.doc, ops);
        slot.doc.revision += 1;
        slot.dirty = true;
        slot.undo.push(inverse);
        slot.redo.length = 0;
        const txnId = `stub-txn-${txnSeq++}`;
        emitEvent('doc.applied', {
          docId,
          revision: slot.doc.revision,
          txnId,
          author: { kind: 'human', id: 'local', name: 'Designer' },
          label,
          ops,
          touched: [...touched],
        });
        return { revision: slot.doc.revision, txnId };
      }
      case 'doc.undo': {
        const docId = String(params.docId ?? '');
        const slot = requireSlot(docId);
        const inv = slot.undo.pop();
        if (!inv) return null;
        const { inverse, touched } = applyOps(slot.doc, inv);
        slot.doc.revision += 1;
        slot.redo.push(inverse);
        emitEvent('doc.applied', {
          docId,
          revision: slot.doc.revision,
          txnId: `stub-txn-${txnSeq++}`,
          author: { kind: 'human', id: 'local', name: 'Designer' },
          label: 'Undo',
          ops: inv,
          touched: [...touched],
        });
        return { revision: slot.doc.revision };
      }
      case 'doc.redo': {
        const docId = String(params.docId ?? '');
        const slot = requireSlot(docId);
        const redoOps = slot.redo.pop();
        if (!redoOps) return null;
        const { inverse, touched } = applyOps(slot.doc, redoOps);
        slot.doc.revision += 1;
        slot.undo.push(inverse);
        emitEvent('doc.applied', {
          docId,
          revision: slot.doc.revision,
          txnId: `stub-txn-${txnSeq++}`,
          author: { kind: 'human', id: 'local', name: 'Designer' },
          label: 'Redo',
          ops: redoOps,
          touched: [...touched],
        });
        return { revision: slot.doc.revision };
      }
      case 'selection.set':
      case 'render.respond':
        return undefined;
      case 'project.files':
      case 'agents.list':
      case 'activity.list':
      case 'chat.runs':
      case 'chat.list':
      case 'chat.queued':
      case 'library.list':
      case 'icons.custom.list':
      case 'memory.list':
      case 'mcp.list':
      case 'mcp.importCandidates':
        return [];
      case 'app.info':
        return STUB_INFO;
      case 'settings.get':
        return settings;
      case 'settings.set': {
        const autosave = params.autosave as Partial<AppSettings['autosave']> | undefined;
        if (autosave) settings = { autosave: { ...settings.autosave, ...autosave } };
        return settings;
      }
      case 'chat.warm':
        return {
          threadId: typeof params.threadId === 'string' ? params.threadId : 'stub-thread',
          warm: false,
        };
      case 'agents.models':
        return { agent: String(params.agent ?? 'claude'), installed: false, source: 'fallback', models: [] };
      case 'accounts.overview':
        return STUB_ACCOUNTS;
      case 'skills.list':
        return STUB_SKILLS;
      case 'providers.overview':
        return STUB_PROVIDERS;
      default: {
        const stage = stageFor(method);
        logOnce(`rpc.${method}`, stage);
        throw Object.assign(new Error(notAvailableMessage(method, stage)), { code: 'not_available' });
      }
    }
  };

  return {
    send(msg: Message) {
      if (msg.t !== 'req') return;
      try {
        const result = handle(msg.method, (msg.params ?? {}) as Record<string, unknown>);
        emit({ t: 'res', id: msg.id, ok: true, result });
      } catch (e) {
        const err = e as Error & { code?: string };
        emit({
          t: 'res',
          id: msg.id,
          ok: false,
          error: { code: err.code ?? 'STUB_ERROR', message: err.message },
        });
      }
    },
    onMessage(cb) {
      subs.push(cb);
    },
  };
}
