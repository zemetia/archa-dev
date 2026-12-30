import type { Document, DocumentSummary } from '@archa/bindings';
import { RpcClient } from '@archa/protocol';
import { describe, expect, it, vi } from 'vitest';
import type { DocumentChangedPayload, AgentApi, DocumentsApi } from '../adapter';
import { createTauriCore, parseModelCatalog } from './tauri-core';

function makeDoc(id: string, name: string): Document {
  return {
    meta: { id, name, formatVersion: 5, createdWith: 'archadev-tauri@2.0.0' },
    pages: [{ id: `page-${id}`, name: 'Page 1', rootId: `root-${id}` }],
    nodes: {
      [`root-${id}`]: {
        type: 'page',
        id: `root-${id}`,
        name: 'Page 1',
        parentId: null,
        x: 0,
        y: 0,
        width: 0,
        height: 0,
        visible: true,
        locked: false,
        opacity: 1,
        rotation: 0,
        sizing: { horizontal: 'fixed', vertical: 'fixed' },
        absolute: false,
        meta: {},
        children: [],
      },
    },
    variables: [],
    comments: [],
  };
}

function makeSummary(id: string, name: string, path: string | null = null, dirty = false): DocumentSummary {
  return {
    id,
    name,
    source: path ? 'legacy' : 'store',
    path,
    pages: 1,
    open: true,
    dirty,
    modifiedAt: 1700000000,
  };
}

describe('createTauriCore', () => {
  it('routes Stage 2 document lifecycle, project files, and live IPC events through @archa/platform', async () => {
    const storeDocs = new Map<string, Document>([['doc-1', makeDoc('doc-1', 'Deck')]]);
    const summaries = new Map<string, DocumentSummary>([
      ['doc-1', makeSummary('doc-1', 'Deck', 'C:\\designs\\Deck.archa', false)],
    ]);

    let onDocChanged: ((id: string) => void) | undefined;
    let onAgentsChanged: ((count: number) => void) | undefined;
    let onAgentEvent: ((ev: unknown) => void) | undefined;

    const docsApi: DocumentsApi = {
      list: vi.fn(async () => [...summaries.values()]),
      create: vi.fn(async (title: string) => {
        const d = makeDoc('doc-2', title);
        storeDocs.set('doc-2', d);
        summaries.set('doc-2', makeSummary('doc-2', title));
        return d;
      }),
      get: vi.fn(async (id: string) => {
        const d = storeDocs.get(id);
        if (!d) throw new Error(`missing ${id}`);
        return d;
      }),
      delete: vi.fn(async () => true),
      open: vi.fn(async (reference: string) => {
        const d = makeDoc('legacy-1', 'Imported');
        const s = makeSummary('legacy-1', 'Imported', reference, false);
        storeDocs.set('legacy-1', d);
        summaries.set('legacy-1', s);
        return { summary: s, report: null };
      }),
      save: vi.fn(async (doc?: string, path?: string) => {
        const id = doc ?? 'doc-1';
        const s = makeSummary(id, summaries.get(id)?.name ?? 'Saved', path ?? null, false);
        summaries.set(id, s);
        return s;
      }),
      getState: vi.fn(async () => {
        throw new Error('unused');
      }),
      listProjectFiles: vi.fn(async () => [makeSummary('proj-1', 'Home', 'C:\\proj\\.design\\Home.archa')]),
      readAsset: vi.fn(async () => new ArrayBuffer(0)),
      applyOps: vi.fn(async (doc, ops) => ({
        docId: doc,
        revision: 1,
        ops,
        touched: [],
        dirty: false,
      })),
      undo: vi.fn(async (doc) => ({
        docId: doc,
        revision: 2,
        ops: [],
        touched: [],
        dirty: false,
      })),
      redo: vi.fn(async (doc) => ({
        docId: doc,
        revision: 3,
        ops: [],
        touched: [],
        dirty: false,
      })),
      rename: vi.fn(async (doc, name) => makeSummary(doc, name, null, false)),
      onChanged: vi.fn((cb) => {
        onDocChanged = cb;
        return () => {};
      }),
    };

    const agentApi: AgentApi = {
      run: vi.fn(async () => ''),
      runCli: vi.fn(async () => {
        onAgentEvent?.({ kind: 'thinking', text: 'Planning' });
        onAgentEvent?.({ kind: 'thought', text: 'Planning', ms: 12 });
        onAgentEvent?.({ kind: 'final', text: 'All set' });
        return { finalText: 'All set', failed: false };
      }),
      stopRun: vi.fn(async () => true),
      onEvent: vi.fn((cb) => {
        onAgentEvent = cb;
        return () => {};
      }),
      getIpcStatus: vi.fn(async () => ({ listening: true, connectedAgents: 1 })),
      onChanged: vi.fn((cb) => {
        onAgentsChanged = cb;
        return () => {};
      }),
      providersOverview: vi.fn(async () => ({ providers: [], settings: { llm: { provider: null, model: null }, image: { provider: null, model: null }, decision: { provider: null, model: null } }, vault: 'memory' })),
      providersSetKey: vi.fn(async () => ({})),
      providersSelect: vi.fn(async () => ({})),
      providersModels: vi.fn(async () => ({ models: [], cached: false })),
      providersTest: vi.fn(async () => ({ ok: true, message: 'ok', latencyMs: 1 })),
      aiComplete: vi.fn(async () => ({ text: 'ok', model: 'm' })),
      aiGenerateImage: vi.fn(async () => ({ images: [], model: 'm' })),
      aiDecide: vi.fn(async () => ({ choice: 'a', reason: 'r' })),
      listAdapters: vi.fn(async () => []),
      probeAdapters: vi.fn(async () => []),
      listModels: vi.fn(async () => ({
        agent: 'claude',
        installed: true,
        source: 'cli',
        models: [{ id: 'claude-sonnet-5-5', label: 'Sonnet 5.5', agent: 'claude', group: 'main', needsUpdate: false, effortLevels: ['low'], fastMode: false }],
      })),
      chatList: vi.fn(async () => []),
      chatAppend: vi.fn(async () => {}),
      chatDeleteThread: vi.fn(async () => {}),
      memoryList: vi.fn(async () => []),
      memoryRemember: vi.fn(async (key: string, text: string) => ({ id: 'mem-1', key, text, updatedAt: 1 })),
      memoryForget: vi.fn(async () => true),
      memoryRecall: vi.fn(async () => []),
      orchestraDelegate: vi.fn(async () => ({ threadId: 'worker-1', status: 'queued' })),
      orchestraTell: vi.fn(async () => ({ threadId: 'worker-1', queued: true })),
      orchestraWait: vi.fn(async () => []),
      orchestraList: vi.fn(async () => []),
      skillsList: vi.fn(async () => ({
        skills: [
          {
            id: 'builtin:design-svg',
            name: 'design-svg',
            description: 'Draw custom SVG',
            source: 'builtin',
            dir: '/skills/design-svg',
            enabled: true,
          },
        ],
        libraryDir: '/data/skills',
        sources: [],
      })),
      skillsRead: vi.fn(async () => ({ content: '---\nname: design-svg\n---\n' })),
      readSkill: vi.fn(async () => ({ text: '---\nname: design-svg\n---\n' })),
      accountsOverview: vi.fn(async () => ({ clis: [], accounts: [], profilesDir: '' })),
      accountsCreate: vi.fn(async () => ({})),
      accountsUpdate: vi.fn(async () => ({})),
      accountsDelete: vi.fn(async () => {}),
      accountsCaptureHost: vi.fn(async () => ({})),
      accountsUseOnHost: vi.fn(async () => {}),
      accountsLoginStart: vi.fn(async () => ({ active: false, url: '', output: '', needsCode: false })),
      accountsLoginCode: vi.fn(async () => ({})),
      accountsLoginCancel: vi.fn(async () => {}),
      openExternalUrl: vi.fn(async () => {}),
    };

    const client = new RpcClient(createTauriCore(docsApi, agentApi));
    const appliedEvents: Array<{ docId: string; revision: number }> = [];
    const agentEvents: Array<number> = [];
    client.on('doc.applied', (e) => appliedEvents.push({ docId: e.docId, revision: e.revision }));
    client.on('agents.changed', (agents) => agentEvents.push(agents.length));

    const { active } = await client.call('workspace.restore', { project: null });
    expect(active).toBe('doc-1');

    const agents = await client.call('agents.list');
    expect(agents).toHaveLength(1);
    expect(agents[0]?.kind).toBe('mcp');

    const created = await client.call('doc.new', { name: 'New Deck' });
    expect(created.docId).toBe('doc-2');

    const opened = await client.call('doc.open', { path: 'C:\\legacy\\Old.archa', project: null });
    expect(opened.docId).toBe('legacy-1');

    await client.call('doc.save', { docId: 'legacy-1', path: 'C:\\out\\Saved.archa' });
    expect(docsApi.save).toHaveBeenCalledWith('legacy-1', 'C:\\out\\Saved.archa');

    const files = await client.call('project.files', { project: 'C:\\proj' });
    expect(files).toHaveLength(1);
    expect(files[0]?.name).toBe('Home');

    // Simulate live MCP update and agent disconnect.
    storeDocs.set('legacy-1', makeDoc('legacy-1', 'Imported Updated'));
    onDocChanged?.('legacy-1');
    onAgentsChanged?.(0);
    await new Promise((resolve) => setTimeout(resolve, 20));

    expect(appliedEvents.some((e) => e.docId === 'legacy-1')).toBe(true);
    expect(agentEvents).toContain(0);

    // Stage 3: doc.apply persists via docsApi.applyOps and suppresses its own echo.
    await client.call('doc.snapshot', { docId: 'legacy-1' });
    const countBefore = appliedEvents.length;
    await client.call('doc.apply', {
      docId: 'legacy-1',
      baseRevision: 0,
      label: 'Add Frame',
      ops: [
        {
          op: 'insert',
          parentId: 'root-legacy-1',
          node: {
            type: 'frame',
            id: 'frame-1',
            name: 'Hero',
            parentId: 'root-legacy-1',
            x: 0,
            y: 0,
            width: 300,
            height: 200,
            visible: true,
            locked: false,
            opacity: 1,
            rotation: 0,
            sizing: { horizontal: 'fixed', vertical: 'fixed' },
            absolute: false,
            meta: {},
            fills: [],
            strokes: [],
            effects: [],
            children: [],
            cornerRadius: 0,
            clip: true,
            layout: 'none',
            gap: 0,
            padding: { top: 0, right: 0, bottom: 0, left: 0 },
            align: 'start',
            justify: 'start',
            wrap: 0,
            lineGap: null,
          },
        },
      ],
    });
    expect(docsApi.applyOps).toHaveBeenCalledTimes(1);
    onDocChanged?.('legacy-1');
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(appliedEvents.length).toBe(countBefore + 1);

    // Stage 3: undo/redo/rename route to Rust backend.
    await client.call('doc.undo', { docId: 'legacy-1' });
    expect(docsApi.undo).toHaveBeenCalledWith('legacy-1');
    await client.call('doc.redo', { docId: 'legacy-1' });
    expect(docsApi.redo).toHaveBeenCalledWith('legacy-1');
    await client.call('doc.rename', { docId: 'legacy-1', name: 'Renamed Deck' });
    expect(docsApi.rename).toHaveBeenCalledWith('legacy-1', 'Renamed Deck');

    // Stage 6: providers, agent models, memory, and orchestra route to Rust backend.
    await client.call('providers.overview');
    expect(agentApi.providersOverview).toHaveBeenCalledTimes(1);
    const models = await client.call('agents.models', { agent: 'claude' });
    expect(models.models).toHaveLength(1);
    expect(agentApi.listModels).toHaveBeenCalledWith('claude', false);

    // F7: skills.list, skills.read, and agent.readSkill route to Rust backend.
    const skillsOverview = await client.call('skills.list', { docId: 'legacy-1' });
    expect(agentApi.skillsList).toHaveBeenCalledWith('legacy-1');
    expect(skillsOverview.skills).toHaveLength(1);
    const skillMd = await client.call('skills.read', { id: 'builtin:design-svg' });
    expect(agentApi.skillsRead).toHaveBeenCalledWith('builtin:design-svg');
    expect(skillMd.content).toContain('design-svg');
    const agentSkill = await client.call('agent.readSkill', { name: 'design-svg', file: 'refs/a.md' });
    expect(agentApi.readSkill).toHaveBeenCalledWith('design-svg', 'refs/a.md');
    expect(agentSkill.text).toContain('design-svg');

    const thinkingEvents: string[] = [];
    const messageRoles: string[] = [];
    const runEvents: Array<{ runId: string; status: string }> = [];
    client.on('chat.thinking', (d) => thinkingEvents.push(d.text));
    client.on('chat.message', (m) => messageRoles.push(m.role));
    client.on('chat.run', (r) => runEvents.push({ runId: r.runId, status: r.status }));
    const sent = await client.call('chat.send', { docId: 'legacy-1', agent: 'claude', prompt: 'Design hero' });
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(agentApi.runCli).toHaveBeenCalledWith({
      adapter: 'claude',
      prompt: 'Design hero',
      runId: sent.runId,
      docId: 'legacy-1',
    });
    expect(thinkingEvents).toContain('Planning');
    expect(messageRoles).toContain('thinking');
    expect(messageRoles).toContain('agent');
    expect(runEvents.some((r) => r.runId === sent.runId && r.status === 'finished')).toBe(true);
  });

  it('supports parallel chat runs routed by runId and reports failed status on failed outcomes', async () => {
    let onAgentEvent: ((ev: unknown) => void) | undefined;
    const resolvers = new Map<string, (val: unknown) => void>();

    const docsApi: DocumentsApi = {
      list: vi.fn(async () => []),
      create: vi.fn(async () => makeDoc('doc-1', 'Deck')),
      get: vi.fn(async () => makeDoc('doc-1', 'Deck')),
      delete: vi.fn(async () => true),
      open: vi.fn(async () => ({ summary: makeSummary('doc-1', 'Deck'), report: null })),
      save: vi.fn(async () => makeSummary('doc-1', 'Deck')),
      getState: vi.fn(async () => {
        throw new Error('unused');
      }),
      listProjectFiles: vi.fn(async () => []),
      readAsset: vi.fn(async () => new ArrayBuffer(0)),
      applyOps: vi.fn(async (doc, ops) => ({ docId: doc, revision: 1, ops, touched: [], dirty: false })),
      undo: vi.fn(async () => null),
      redo: vi.fn(async () => null),
      rename: vi.fn(async (doc, name) => makeSummary(doc, name)),
      onChanged: vi.fn(() => () => {}),
    };

    const agentApi: AgentApi = {
      run: vi.fn(async () => ''),
      runCli: vi.fn(
        (cfg) =>
          new Promise((resolve) => {
            const c = cfg as { runId: string };
            resolvers.set(c.runId, resolve);
          }),
      ),
      stopRun: vi.fn(async () => true),
      onEvent: vi.fn((cb) => {
        onAgentEvent = cb;
        return () => {};
      }),
      getIpcStatus: vi.fn(async () => ({ listening: true, connectedAgents: 0 })),
      onChanged: vi.fn(() => () => {}),
      providersOverview: vi.fn(async () => ({})),
      providersSetKey: vi.fn(async () => ({})),
      providersSelect: vi.fn(async () => ({})),
      providersModels: vi.fn(async () => ({})),
      providersTest: vi.fn(async () => ({})),
      aiComplete: vi.fn(async () => ({})),
      aiGenerateImage: vi.fn(async () => ({})),
      aiDecide: vi.fn(async () => ({})),
      listAdapters: vi.fn(async () => []),
      probeAdapters: vi.fn(async () => []),
      listModels: vi.fn(async () => []),
      chatList: vi.fn(async () => []),
      chatAppend: vi.fn(async () => {}),
      chatDeleteThread: vi.fn(async () => {}),
      memoryList: vi.fn(async () => []),
      memoryRemember: vi.fn(async () => ({})),
      memoryForget: vi.fn(async () => true),
      memoryRecall: vi.fn(async () => []),
      orchestraDelegate: vi.fn(async () => ({})),
      orchestraTell: vi.fn(async () => ({})),
      orchestraWait: vi.fn(async () => []),
      orchestraList: vi.fn(async () => []),
      skillsList: vi.fn(async () => ({ skills: [], libraryDir: '', sources: [] })),
      skillsRead: vi.fn(async () => ({ content: '' })),
      readSkill: vi.fn(async () => ({ text: '' })),
      accountsOverview: vi.fn(async () => ({ clis: [], accounts: [], profilesDir: '' })),
      accountsCreate: vi.fn(async () => ({})),
      accountsUpdate: vi.fn(async () => ({})),
      accountsDelete: vi.fn(async () => {}),
      accountsCaptureHost: vi.fn(async () => ({})),
      accountsUseOnHost: vi.fn(async () => {}),
      accountsLoginStart: vi.fn(async () => ({ active: false, url: '', output: '', needsCode: false })),
      accountsLoginCode: vi.fn(async () => ({})),
      accountsLoginCancel: vi.fn(async () => {}),
      openExternalUrl: vi.fn(async () => {}),
    };

    const client = new RpcClient(createTauriCore(docsApi, agentApi));
    const messages: Array<{ runId: string; threadId?: string; role: string; text: string }> = [];
    const runStatuses: Array<{ runId: string; status: string }> = [];
    client.on('chat.message', (m) =>
      messages.push({ runId: m.runId, threadId: m.threadId, role: m.role, text: m.text }),
    );
    client.on('chat.run', (r) => runStatuses.push({ runId: r.runId, status: r.status }));

    const runA = await client.call('chat.send', {
      docId: 'doc-1',
      threadId: 'thread-a',
      agent: 'claude',
      prompt: 'Task A',
    });
    const runB = await client.call('chat.send', {
      docId: 'doc-1',
      threadId: 'thread-b',
      agent: 'codex',
      prompt: 'Task B',
    });

    const active = await client.call('chat.runs');
    expect(active).toHaveLength(2);

    // Emit interleaved events for both runs.
    onAgentEvent?.({ runId: runB.runId, kind: 'text', text: 'From B' });
    onAgentEvent?.({ runId: runA.runId, kind: 'text', text: 'From A' });
    // The closing `final` repeats the last reply: it must not show up twice.
    onAgentEvent?.({ runId: runA.runId, kind: 'final', text: 'From A' });
    await new Promise((resolve) => setTimeout(resolve, 10));
    expect(messages.filter((m) => m.threadId === 'thread-a' && m.text === 'From A')).toHaveLength(1);
    // A final that equals an EARLIER reply (not the last one shown) is a real message.
    onAgentEvent?.({ runId: runA.runId, kind: 'text', text: 'Ok' });
    onAgentEvent?.({ runId: runA.runId, kind: 'text', text: 'Working on it' });
    onAgentEvent?.({ runId: runA.runId, kind: 'final', text: 'Ok' });
    await new Promise((resolve) => setTimeout(resolve, 10));
    expect(messages.filter((m) => m.threadId === 'thread-a' && m.text === 'Ok')).toHaveLength(2);
    // "Ok", a tool call, then a final "Ok": the tool call separates them, so both show.
    onAgentEvent?.({ runId: runA.runId, kind: 'text', text: 'Yes' });
    onAgentEvent?.({ runId: runA.runId, kind: 'tool', text: 'set_plan', callId: 'c1' });
    onAgentEvent?.({ runId: runA.runId, kind: 'final', text: 'Yes' });
    await new Promise((resolve) => setTimeout(resolve, 10));
    expect(messages.filter((m) => m.threadId === 'thread-a' && m.text === 'Yes')).toHaveLength(2);

    expect(messages.some((m) => m.threadId === 'thread-a' && m.text === 'From A')).toBe(true);
    expect(messages.some((m) => m.threadId === 'thread-b' && m.text === 'From B')).toBe(true);

    // Resolve runA as succeeded, runB as failed (resolved promise, failed: true).
    resolvers.get(runA.runId)?.({ failed: false, timedOut: false, finalText: 'From A' });
    resolvers.get(runB.runId)?.({ failed: true, timedOut: false, stderr: 'CLI crashed' });
    await new Promise((resolve) => setTimeout(resolve, 20));

    expect(runStatuses.some((r) => r.runId === runA.runId && r.status === 'finished')).toBe(true);
    expect(runStatuses.some((r) => r.runId === runB.runId && r.status === 'failed')).toBe(true);
    expect(
      messages.some((m) => m.threadId === 'thread-b' && m.role === 'error' && m.text === 'CLI crashed'),
    ).toBe(true);
  });

  it('never leaves a run silent: a failed outcome without any error shows its exit code', async () => {
    const docsApi = {
      list: vi.fn(async () => []),
      onChanged: vi.fn(() => () => {}),
    } as unknown as DocumentsApi;
    const agentApi = {
      runCli: vi.fn(async () => ({ failed: true, exitCode: 3, stderr: '', finalText: '' })),
      stopRun: vi.fn(async () => true),
      onEvent: vi.fn(() => () => {}),
      onChanged: vi.fn(() => () => {}),
      getIpcStatus: vi.fn(async () => ({ listening: true, connectedAgents: 0 })),
    } as unknown as AgentApi;
    const client = new RpcClient(createTauriCore(docsApi, agentApi));
    const errors: string[] = [];
    const statuses: string[] = [];
    client.on('chat.message', (m) => {
      if (m.role === 'error') errors.push(m.text);
    });
    client.on('chat.run', (r) => statuses.push(r.status));
    await client.call('chat.send', { docId: 'doc-1', agent: 'claude', prompt: 'hi' });
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(errors).toHaveLength(1);
    expect(errors[0]).toContain('exit code 3');
    expect(statuses).toContain('failed');
  });

  it('forwards pasted images (mime + data, without UI-only thumb) to runCli in badge order', async () => {
    const docsApi = {
      list: vi.fn(async () => []),
      onChanged: vi.fn(() => () => {}),
    } as unknown as DocumentsApi;
    const agentApi = {
      runCli: vi.fn(async () => ({ failed: false, finalText: 'ok' })),
      stopRun: vi.fn(async () => true),
      onEvent: vi.fn(() => () => {}),
      onChanged: vi.fn(() => () => {}),
      getIpcStatus: vi.fn(async () => ({ listening: true, connectedAgents: 0 })),
    } as unknown as AgentApi;
    const client = new RpcClient(createTauriCore(docsApi, agentApi));
    const sent = await client.call('chat.send', {
      docId: 'doc-1',
      agent: 'agy',
      prompt: 'Compare [Image #1] and [Image #2]',
      images: [
        { mime: 'image/png', data: 'cG5nMQ==', thumb: 'data:image/jpeg;base64,t1' },
        { mime: 'image/jpeg', data: 'anBnMg==', thumb: 'data:image/jpeg;base64,t2' },
      ],
    });
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(agentApi.runCli).toHaveBeenCalledWith({
      adapter: 'agy',
      prompt: 'Compare [Image #1] and [Image #2]',
      runId: sent.runId,
      docId: 'doc-1',
      images: [
        { mime: 'image/png', data: 'cG5nMQ==' },
        { mime: 'image/jpeg', data: 'anBnMg==' },
      ],
    });
  });

  it('applies sequential document:changed deltas without full refetch, respects suppressEcho, and falls back on gaps/errors', async () => {
    const storeDocs = new Map<string, Document>([['doc-1', makeDoc('doc-1', 'Deck')]]);
    const summaries = new Map<string, DocumentSummary>([
      ['doc-1', makeSummary('doc-1', 'Deck', null, false)],
    ]);
    let onDocChanged: ((id: string, delta?: DocumentChangedPayload) => void) | undefined;

    const frameNode = (id: string, name: string) => ({
      type: 'frame' as const,
      id,
      name,
      parentId: 'root-doc-1',
      x: 0,
      y: 0,
      width: 400,
      height: 300,
      visible: true,
      locked: false,
      opacity: 1,
      rotation: 0,
      sizing: { horizontal: 'fixed' as const, vertical: 'fixed' as const },
      absolute: false,
      meta: {},
      fills: [],
      strokes: [],
      effects: [],
      children: [],
      cornerRadius: 0,
      clip: true,
      layout: 'none' as const,
      gap: 0,
      padding: { top: 0, right: 0, bottom: 0, left: 0 },
      align: 'start' as const,
      justify: 'start' as const,
      wrap: 0,
      lineGap: null,
    });

    const docsApi: DocumentsApi = {
      list: vi.fn(async () => [...summaries.values()]),
      create: vi.fn(async () => makeDoc('doc-1', 'Deck')),
      get: vi.fn(async (id: string) => {
        const d = storeDocs.get(id);
        if (!d) throw new Error(`missing ${id}`);
        return d;
      }),
      delete: vi.fn(async () => true),
      open: vi.fn(async () => ({ summary: makeSummary('doc-1', 'Deck'), report: null })),
      save: vi.fn(async () => makeSummary('doc-1', 'Deck')),
      getState: vi.fn(async () => {
        throw new Error('unused');
      }),
      listProjectFiles: vi.fn(async () => []),
      readAsset: vi.fn(async () => new ArrayBuffer(0)),
      applyOps: vi.fn(async (doc, ops) => ({
        docId: doc,
        revision: 1,
        ops,
        touched: ['frame-local'],
        dirty: true,
      })),
      undo: vi.fn(async () => null),
      redo: vi.fn(async () => null),
      rename: vi.fn(async (doc, name) => makeSummary(doc, name)),
      onChanged: vi.fn((cb) => {
        onDocChanged = cb;
        return () => {};
      }),
    };

    const agentApi: AgentApi = {
      run: vi.fn(async () => ''),
      runCli: vi.fn(async () => ({})),
      stopRun: vi.fn(async () => true),
      onEvent: vi.fn(() => () => {}),
      getIpcStatus: vi.fn(async () => ({ listening: true, connectedAgents: 1 })),
      onChanged: vi.fn(() => () => {}),
      providersOverview: vi.fn(async () => ({})),
      providersSetKey: vi.fn(async () => ({})),
      providersSelect: vi.fn(async () => ({})),
      providersModels: vi.fn(async () => ({})),
      providersTest: vi.fn(async () => ({})),
      aiComplete: vi.fn(async () => ({})),
      aiGenerateImage: vi.fn(async () => ({})),
      aiDecide: vi.fn(async () => ({})),
      listAdapters: vi.fn(async () => []),
      probeAdapters: vi.fn(async () => []),
      listModels: vi.fn(async () => []),
      chatList: vi.fn(async () => []),
      chatAppend: vi.fn(async () => {}),
      chatDeleteThread: vi.fn(async () => {}),
      memoryList: vi.fn(async () => []),
      memoryRemember: vi.fn(async () => ({})),
      memoryForget: vi.fn(async () => true),
      memoryRecall: vi.fn(async () => []),
      orchestraDelegate: vi.fn(async () => ({})),
      orchestraTell: vi.fn(async () => ({})),
      orchestraWait: vi.fn(async () => []),
      orchestraList: vi.fn(async () => []),
      skillsList: vi.fn(async () => ({ skills: [], libraryDir: '', sources: [] })),
      skillsRead: vi.fn(async () => ({ content: '' })),
      readSkill: vi.fn(async () => ({ text: '' })),
      accountsOverview: vi.fn(async () => ({ clis: [], accounts: [], profilesDir: '' })),
      accountsCreate: vi.fn(async () => ({})),
      accountsUpdate: vi.fn(async () => ({})),
      accountsDelete: vi.fn(async () => {}),
      accountsCaptureHost: vi.fn(async () => ({})),
      accountsUseOnHost: vi.fn(async () => {}),
      accountsLoginStart: vi.fn(async () => ({ active: false, url: '', output: '', needsCode: false })),
      accountsLoginCode: vi.fn(async () => ({})),
      accountsLoginCancel: vi.fn(async () => {}),
      openExternalUrl: vi.fn(async () => {}),
    };

    const client = new RpcClient(createTauriCore(docsApi, agentApi));
    const appliedEvents: Array<{ docId: string; revision: number; ops: unknown[]; touched: string[] }> = [];
    client.on('doc.applied', (e) =>
      appliedEvents.push({ docId: e.docId, revision: e.revision, ops: e.ops, touched: e.touched }),
    );

    await client.call('workspace.restore', { project: null });
    await client.call('doc.snapshot', { docId: 'doc-1' });

    // Local mutation sets backendRevision=1 and suppressEcho=1.
    await client.call('doc.apply', {
      docId: 'doc-1',
      baseRevision: 0,
      label: 'Local frame',
      ops: [{ op: 'insert', parentId: 'root-doc-1', node: frameNode('frame-local', 'Local') }],
    });
    const listCallsAfterLocal = vi.mocked(docsApi.list).mock.calls.length;
    const getCallsAfterLocal = vi.mocked(docsApi.get).mock.calls.length;
    const appliedAfterLocal = appliedEvents.length;

    // Echo for our own mutation (revision 1) is suppressed and keeps backendRevision=1.
    onDocChanged?.('doc-1', {
      id: 'doc-1',
      revision: 1,
      ops: [{ op: 'insert', parentId: 'root-doc-1', node: frameNode('frame-local', 'Local') }],
      touched: ['frame-local'],
      dirty: true,
    });
    await new Promise((resolve) => setTimeout(resolve, 15));
    expect(appliedEvents.length).toBe(appliedAfterLocal);
    expect(docsApi.get).toHaveBeenCalledTimes(getCallsAfterLocal);
    expect(docsApi.list).toHaveBeenCalledTimes(listCallsAfterLocal);

    // 1. Sequential external delta (revision 2): fast path, NO list/get IPC calls.
    const insertExternal = {
      op: 'insert' as const,
      parentId: 'root-doc-1',
      node: frameNode('frame-ext', 'External'),
    };
    onDocChanged?.('doc-1', {
      id: 'doc-1',
      revision: 2,
      ops: [insertExternal],
      touched: ['frame-ext'],
      dirty: true,
    });
    await new Promise((resolve) => setTimeout(resolve, 15));

    expect(docsApi.get).toHaveBeenCalledTimes(getCallsAfterLocal);
    expect(docsApi.list).toHaveBeenCalledTimes(listCallsAfterLocal);
    expect(appliedEvents.length).toBe(appliedAfterLocal + 1);
    const deltaEv = appliedEvents.at(-1);
    expect(deltaEv?.revision).toBe(2);
    expect(deltaEv?.ops).toHaveLength(1);
    expect(deltaEv?.touched).toEqual(['frame-ext']);

    // Duplicate revision 2 is ignored without refetch.
    onDocChanged?.('doc-1', { id: 'doc-1', revision: 2, ops: [insertExternal], dirty: true });
    await new Promise((resolve) => setTimeout(resolve, 15));
    expect(appliedEvents.length).toBe(appliedAfterLocal + 1);
    expect(docsApi.get).toHaveBeenCalledTimes(getCallsAfterLocal);

    // 2. Non-sequential revision gap (revision 5 != 2 + 1): falls back to full fetch.
    onDocChanged?.('doc-1', { id: 'doc-1', revision: 5, ops: [], dirty: true });
    await new Promise((resolve) => setTimeout(resolve, 15));
    expect(docsApi.list).toHaveBeenCalledTimes(listCallsAfterLocal + 1);
    expect(docsApi.get).toHaveBeenCalledTimes(getCallsAfterLocal + 1);
    expect(appliedEvents.length).toBe(appliedAfterLocal + 2);
    expect(appliedEvents.at(-1)?.ops).toEqual([]);

    // 3. Invalid op on sequential revision (revision 6): falls back to full fetch.
    onDocChanged?.('doc-1', {
      id: 'doc-1',
      revision: 6,
      ops: [{ op: 'update', id: 'does-not-exist', patch: { name: 'Bad' } }],
      dirty: true,
    });
    await new Promise((resolve) => setTimeout(resolve, 15));
    expect(docsApi.list).toHaveBeenCalledTimes(listCallsAfterLocal + 2);
    expect(docsApi.get).toHaveBeenCalledTimes(getCallsAfterLocal + 2);

    // 4. ID-only event (no delta): falls back to full fetch.
    onDocChanged?.('doc-1');
    await new Promise((resolve) => setTimeout(resolve, 15));
    expect(docsApi.list).toHaveBeenCalledTimes(listCallsAfterLocal + 3);
    expect(docsApi.get).toHaveBeenCalledTimes(getCallsAfterLocal + 3);

    // 5. Late event after fallback does NOT poison backendRevision: N then N+1 both fall back safely
    // instead of letting N+1 pass the +1 check and double-applying ops.
    onDocChanged?.('doc-1', { id: 'doc-1', revision: 3, ops: [], dirty: true });
    await new Promise((resolve) => setTimeout(resolve, 15));
    expect(docsApi.list).toHaveBeenCalledTimes(listCallsAfterLocal + 4);
    expect(docsApi.get).toHaveBeenCalledTimes(getCallsAfterLocal + 4);

    onDocChanged?.('doc-1', {
      id: 'doc-1',
      revision: 4,
      ops: [{ op: 'insert', parentId: 'root-doc-1', node: frameNode('frame-late', 'Late') }],
      dirty: true,
    });
    await new Promise((resolve) => setTimeout(resolve, 15));
    expect(docsApi.list).toHaveBeenCalledTimes(listCallsAfterLocal + 5);
    expect(docsApi.get).toHaveBeenCalledTimes(getCallsAfterLocal + 5);
    expect(appliedEvents.at(-1)?.ops).toEqual([]);
  });
});

describe('parseModelCatalog', () => {
  it('keeps valid models and drops malformed ones', () => {
    const c = parseModelCatalog(
      {
        agent: 'claude',
        installed: true,
        source: 'cli',
        cliVersion: '2.1.337',
        updateCommand: 'claude update',
        models: [
          {
            id: 'claude-opus-5-5',
            label: 'Opus 5.5',
            agent: 'claude',
            group: 'main',
            minCliVersion: '2.1.280',
            needsUpdate: false,
            effortLevels: ['low', 'medium', 5],
            defaultEffort: 'medium',
            fastMode: true,
          },
          { label: 'no id' },
          null,
          { id: 'x', defaultEffort: 'high', effortLevels: ['low'] },
        ],
      },
      'claude',
    );
    expect(c.source).toBe('cli');
    expect(c.models.map((m) => m.id)).toEqual(['claude-opus-5-5', 'x']);
    expect(c.models[0]).toMatchObject({ effortLevels: ['low', 'medium'], fastMode: true, defaultEffort: 'medium' });
    expect(c.models[1]).toMatchObject({ label: 'x', group: 'main', needsUpdate: false });
    expect(c.models[1]?.defaultEffort).toBeUndefined();
    expect(c.updateCommand).toBe('claude update');
  });

  it('turns garbage into an empty fallback catalog', () => {
    expect(parseModelCatalog(null, 'agy')).toEqual({ agent: 'agy', installed: false, source: 'fallback', models: [], stale: false });
    expect(parseModelCatalog([], 'agy').models).toEqual([]);
  });
});
