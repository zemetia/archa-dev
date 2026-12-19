import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import type { Channel } from '@archa/protocol';
import { ADAPTERS, type Adapter } from '@archa/agents';
import { newHost } from './helpers';

/* No web research before Build unless asked (blueprint AGENT_BRIDGE/08): the core refuses the browser too. */

let home: string;
beforeEach(() => {
  home = mkdtempSync(join(tmpdir(), 'archa-browser-gate-'));
  process.env.ARCHA_HOME = home;
});
afterEach(() => {
  delete process.env.ARCHA_HOME;
  rmSync(home, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
});

const channel = (): Channel => ({ send: () => {}, onMessage: () => {} });
// A turn that stays busy while the test calls tools as its agent.
const fake = {
  id: 'fake', label: 'Fake', bin: 'node',
  build: ({ prompt }: { prompt: string }) => ({ args: ['-e', 'setTimeout(() => {}, 3000)'], stdin: prompt }),
  parser: () => ({ line: () => [] }),
  models: async () => ({ models: [], source: '' }),
} as unknown as Adapter;

describe('browser gate', () => {
  beforeEach(() => { ADAPTERS.push(fake); });
  afterEach(() => { ADAPTERS.splice(ADAPTERS.indexOf(fake), 1); });

  it('refuses the browser on a design turn that did not ask for research, allows it when asked', async () => {
    const ws = newHost();
    ws.attach(channel(), { kind: 'renderer', name: 'window' });
    const docId = ws.ctx.summaries()[0]!.id;
    const plain = ws.chat.send(docId, 'fake', 'Design a landing page for a coffee shop.');
    const asAgent = (runId: string) => ws.attach(channel(), { kind: 'mcp', name: 'fake', agentId: 'fake', runId });
    await expect(ws.handlers['agent.browser']({ action: 'open', url: 'https://example.com' }, asAgent(plain.runId))).rejects.toThrow(/browser is off for this request/);
    const asked = ws.chat.send(docId, 'fake', 'Research coffee shop sites, then design a landing page.');
    // Past the gate: headless has no browser, so the bridge refuses instead.
    await expect(ws.handlers['agent.browser']({ action: 'open', url: 'https://example.com' }, asAgent(asked.runId))).rejects.toThrow(/needs the ArchaDev app/);
    // A terminal agent (no run) is not limited.
    await expect(ws.handlers['agent.browser']({ action: 'open', url: 'https://example.com' }, ws.attach(channel(), { kind: 'mcp', name: 'term', agentId: 'claude' }))).rejects.toThrow(/needs the ArchaDev app/);
    ws.chat.stop(plain.runId);
    ws.chat.stop(asked.runId);
    await new Promise<void>((resolve) => { const t = setInterval(() => { if (!ws.chat.active().length) { clearInterval(t); setTimeout(resolve, 200); } }, 20); });
  }, 20_000);
});
