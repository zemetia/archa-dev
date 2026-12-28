import { RpcClient } from '@archa/protocol';
import { describe, expect, it, vi } from 'vitest';
import type { AgentApi, DocumentsApi } from '../adapter';
import { createTauriCore } from './tauri-core';

type Outcome = { failed?: boolean; stopped?: boolean; stderr?: string };

/** Agent backend whose turns end only when the test says so (or when `stopRun` kills them). */
function setup() {
  const settle = new Map<string, (o: Outcome) => void>();
  const prompts: string[] = [];
  const agentApi = {
    runCli: vi.fn((cfg: unknown) => {
      const c = cfg as { runId: string; prompt: string };
      prompts.push(c.prompt);
      return new Promise<Outcome>((resolve) => settle.set(c.runId, resolve));
    }),
    stopRun: vi.fn(async (runId: string) => {
      settle.get(runId)?.({ stopped: true });
      return true;
    }),
    onEvent: vi.fn(() => () => {}),
    onChanged: vi.fn(() => () => {}),
    chatList: vi.fn(async () => []),
    chatAppend: vi.fn(async () => {}),
  } as unknown as AgentApi;
  const docsApi = {
    list: vi.fn(async () => []),
    onChanged: vi.fn(() => () => {}),
  } as unknown as DocumentsApi;
  const client = new RpcClient(createTauriCore(docsApi, agentApi));
  const queues: Array<{ threadId: string; texts: string[]; paused?: boolean }> = [];
  const runs: Array<{ runId: string; status: string }> = [];
  client.on('chat.queue', (q) =>
    queues.push({ threadId: q.threadId, texts: q.items.map((i) => i.text), paused: q.paused }),
  );
  client.on('chat.run', (r) => runs.push({ runId: r.runId, status: r.status }));
  const finish = (runId: string, o: Outcome = {}) => settle.get(runId)?.(o);
  const lastQueue = (threadId: string) =>
    [...queues].reverse().find((q) => q.threadId === threadId);
  return { client, agentApi, prompts, finish, queues, runs, lastQueue };
}
const tick = () => new Promise((r) => setTimeout(r, 0));
const send = (t: ReturnType<typeof setup>, prompt: string, threadId?: string, now?: boolean) =>
  t.client.call('chat.send', { docId: 'd', agent: 'agy', prompt, threadId, now });

describe('chat queue through the core', () => {
  it('queues while busy, keeps order, and runs the next when the turn finishes', async () => {
    const t = setup();
    const a = await send(t, 'A');
    const q1 = await send(t, 'B', a.threadId);
    await send(t, 'C', a.threadId);
    expect(q1.queued).toBe(true);
    expect(t.prompts).toEqual(['A']);
    await tick();
    expect(t.lastQueue(a.threadId)?.texts).toEqual(['B', 'C']);

    t.finish(a.runId);
    await tick();
    expect(t.prompts).toEqual(['A', 'B']);
    expect(t.lastQueue(a.threadId)?.texts).toEqual(['C']);
    const runB = t.runs.filter((r) => r.status === 'running').at(-1);
    t.finish(runB?.runId ?? '');
    await tick();
    expect(t.prompts).toEqual(['A', 'B', 'C']);
  });

  it('does not leak a queue into another conversation', async () => {
    const t = setup();
    const a = await send(t, 'A');
    const b = await send(t, 'other');
    expect(b.threadId).not.toBe(a.threadId);
    await send(t, 'A2', a.threadId);
    t.finish(b.runId);
    await tick();
    expect(t.prompts).toEqual(['A', 'other']); // A2 still waits for A, not for the other chat
    expect(await t.client.call('chat.queued', { threadId: b.threadId })).toEqual([]);
  });

  it('pauses after a stopped turn and resumes on request', async () => {
    const t = setup();
    const a = await send(t, 'A');
    await send(t, 'B', a.threadId);
    await t.client.call('chat.stop', { runId: a.runId });
    await tick();
    expect(t.prompts).toEqual(['A']); // nothing sent silently
    expect(t.lastQueue(a.threadId)).toMatchObject({ texts: ['B'], paused: true });
    await t.client.call('chat.resumeQueue', { threadId: a.threadId });
    await tick();
    expect(t.prompts).toEqual(['A', 'B']);
  });

  it('pauses after a failed turn and clear drops the queue', async () => {
    const t = setup();
    const a = await send(t, 'A');
    await send(t, 'B', a.threadId);
    t.finish(a.runId, { failed: true });
    await tick();
    expect(t.prompts).toEqual(['A']);
    expect(t.lastQueue(a.threadId)?.paused).toBe(true);
    await t.client.call('chat.clearQueue', { threadId: a.threadId });
    await tick();
    expect(t.lastQueue(a.threadId)).toMatchObject({ texts: [], paused: false });
  });

  it('send now stops the turn cleanly and runs that message without pausing', async () => {
    const t = setup();
    const a = await send(t, 'A');
    await send(t, 'B', a.threadId);
    await send(t, 'C', a.threadId);
    const [, second] = await t.client.call('chat.queued', { threadId: a.threadId });
    await t.client.call('chat.sendQueued', { threadId: a.threadId, id: second?.id ?? '' });
    await tick();
    expect(t.agentApi.stopRun).toHaveBeenCalledWith(a.runId);
    expect(t.prompts).toEqual(['A', 'C']);
    expect(t.lastQueue(a.threadId)).toMatchObject({ texts: ['B'], paused: false });
  });

  it('a message sent with now interrupts the running turn', async () => {
    const t = setup();
    const a = await send(t, 'A');
    await send(t, 'urgent', a.threadId, true);
    await tick();
    expect(t.prompts).toEqual(['A', 'urgent']);
  });

  it('edits and removes queued messages', async () => {
    const t = setup();
    const a = await send(t, 'A');
    await send(t, 'B', a.threadId);
    await send(t, 'C', a.threadId);
    const [b, c] = await t.client.call('chat.queued', { threadId: a.threadId });
    await t.client.call('chat.editQueued', {
      threadId: a.threadId,
      id: b?.id ?? '',
      text: 'B edited',
    });
    await t.client.call('chat.unqueue', { threadId: a.threadId, id: c?.id ?? '' });
    t.finish(a.runId);
    await tick();
    expect(t.prompts).toEqual(['A', 'B edited']);
  });
});
