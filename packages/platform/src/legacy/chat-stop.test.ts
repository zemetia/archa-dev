import { RpcClient } from '@archa/protocol';
import { describe, expect, it, vi } from 'vitest';
import type { AgentApi, DocumentsApi } from '../adapter';
import { createTauriCore } from './tauri-core';

type Outcome = { failed?: boolean; stopped?: boolean; stderr?: string };

/** An agent backend whose runs end only when the test says so (or when `stopRun` kills them). */
function setup() {
  const settle = new Map<string, (o: Outcome) => void>();
  let onEvent: ((raw: unknown) => void) | undefined;
  const stopRun = vi.fn(async (runId: string) => {
    settle.get(runId)?.({ stopped: true });
    return true;
  });
  const agentApi = {
    runCli: vi.fn(
      (cfg: unknown) =>
        new Promise<Outcome>((resolve) => settle.set((cfg as { runId: string }).runId, resolve)),
    ),
    stopRun,
    onEvent: vi.fn((cb: (raw: unknown) => void) => {
      onEvent = cb;
      return () => {};
    }),
    onChanged: vi.fn(() => () => {}),
    chatList: vi.fn(async () => []),
    chatAppend: vi.fn(async () => {}),
  } as unknown as AgentApi;
  const docsApi = { list: vi.fn(async () => []), onChanged: vi.fn(() => () => {}) } as unknown as DocumentsApi;
  const client = new RpcClient(createTauriCore(docsApi, agentApi));
  const runs: Array<{ runId: string; status: string; persona: string }> = [];
  const messages: Array<{ runId: string; threadId?: string; role: string; text: string; persona?: string }> = [];
  client.on('chat.run', (r) => runs.push({ runId: r.runId, status: r.status, persona: r.persona }));
  client.on('chat.message', (m) =>
    messages.push({ runId: m.runId, threadId: m.threadId, role: m.role, text: m.text, persona: m.persona }),
  );
  return { client, agentApi, stopRun, settle, runs, messages, emit: (e: unknown) => onEvent?.(e) };
}

const tick = () => new Promise((r) => setTimeout(r, 15));

describe('stopping a run', () => {
  it('stops only the named run, ends it as "stopped", and ignores its late events', async () => {
    const t = setup();
    const a = await t.client.call('chat.send', { docId: 'd', agent: 'agy', prompt: 'A' });
    const b = await t.client.call('chat.send', { docId: 'd', agent: 'claude', prompt: 'B' });
    expect(a.threadId).not.toBe(b.threadId);

    await t.client.call('chat.stop', { runId: a.runId });
    await tick();

    expect(t.stopRun).toHaveBeenCalledTimes(1);
    expect(t.stopRun).toHaveBeenCalledWith(a.runId);
    expect(t.runs.find((r) => r.runId === a.runId && r.status === 'stopped')).toBeTruthy();
    expect(t.runs.some((r) => r.runId === b.runId && r.status !== 'running')).toBe(false);
    expect(await t.client.call('chat.runs')).toHaveLength(1);
    expect(t.messages.some((m) => m.runId === a.runId && m.role === 'status' && m.text === 'Stopped')).toBe(true);
    expect(t.messages.some((m) => m.runId === a.runId && m.role === 'error')).toBe(false);

    // A straggler from the dead process must not revive the conversation; the other run still routes.
    t.emit({ runId: a.runId, kind: 'text', text: 'ghost' });
    t.emit({ runId: b.runId, kind: 'text', text: 'alive' });
    await tick();
    expect(t.messages.some((m) => m.text === 'ghost')).toBe(false);
    expect(t.messages.some((m) => m.runId === b.runId && m.text === 'alive')).toBe(true);
  });

  it('a double stop reaches Rust once; stopping an unknown run is harmless', async () => {
    const t = setup();
    const a = await t.client.call('chat.send', { docId: 'd', agent: 'agy', prompt: 'A' });
    await Promise.all([
      t.client.call('chat.stop', { runId: a.runId }),
      t.client.call('chat.stop', { runId: a.runId }),
      t.client.call('chat.stop', { runId: 'nope' }),
    ]);
    expect(t.stopRun).toHaveBeenCalledTimes(1);
  });

  it('after a stop the same conversation can run again with the same persona', async () => {
    const t = setup();
    const a = await t.client.call('chat.send', { docId: 'd', agent: 'agy', prompt: 'A' });
    await t.client.call('chat.stop', { runId: a.runId });
    await tick();
    const again = await t.client.call('chat.send', { docId: 'd', agent: 'agy', prompt: 'next', threadId: a.threadId });
    expect(again.threadId).toBe(a.threadId);
    expect(again.runId).not.toBe(a.runId);
    const personas = t.runs.filter((r) => r.status === 'running').map((r) => r.persona);
    expect(new Set(personas).size).toBe(1);
    t.settle.get(again.runId)?.({});
    await tick();
    expect(t.runs.some((r) => r.runId === again.runId && r.status === 'finished')).toBe(true);
  });

  it('chat.warm hands every new chat its own thread id (the old stub returned one shared id)', async () => {
    const t = setup();
    const a = await t.client.call('chat.warm', { docId: 'd', agent: 'agy' });
    const b = await t.client.call('chat.warm', { docId: 'd', agent: 'agy' });
    expect(a.threadId).not.toBe(b.threadId);
    expect(a.threadId).not.toBe('stub-thread');
    const run = await t.client.call('chat.send', { docId: 'd', agent: 'agy', prompt: 'hi', threadId: b.threadId });
    expect(run.threadId).toBe(b.threadId);
  });

  it('gives parallel conversations different personas and saves each message to history', async () => {
    const t = setup();
    const a = await t.client.call('chat.send', { docId: 'd', agent: 'agy', prompt: 'A' });
    const b = await t.client.call('chat.send', { docId: 'd', agent: 'agy', prompt: 'B' });
    const pa = t.runs.find((r) => r.runId === a.runId)?.persona;
    const pb = t.runs.find((r) => r.runId === b.runId)?.persona;
    expect(pa && pb && pa !== pb).toBe(true);
    await tick();
    expect(t.agentApi.chatAppend).toHaveBeenCalledWith('d', expect.objectContaining({ role: 'user', threadId: a.threadId, persona: pa }));
    expect(t.agentApi.chatAppend).toHaveBeenCalledWith('d', expect.objectContaining({ role: 'user', threadId: b.threadId, persona: pb }));
  });
});
