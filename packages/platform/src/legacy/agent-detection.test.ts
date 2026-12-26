import { RpcClient } from '@archa/protocol';
import { describe, expect, it, vi } from 'vitest';
import type { AgentApi, DocumentsApi } from '../adapter';
import { createTauriCore, parseAdapters } from './tauri-core';

function makeClient(listAdapters: () => Promise<unknown>) {
  const docsApi = { onChanged: vi.fn(() => () => {}) } as unknown as DocumentsApi;
  const agentApi = {
    onChanged: vi.fn(() => () => {}),
    onEvent: vi.fn(() => () => {}),
    listAdapters,
  } as unknown as AgentApi;
  return new RpcClient(createTauriCore(docsApi, agentApi));
}

const DETECTED = [
  {
    id: 'claude',
    label: 'Claude Code',
    available: true,
    bin: 'C:/Users/PT GAR/.local/bin/claude.exe',
    version: '2.1.5 (Claude Code)',
  },
  {
    id: 'agy',
    label: 'Antigravity',
    available: true,
    bin: 'C:/Users/PT GAR/AppData/Local/agy/bin/agy.exe',
    error: '`--version` timed out after 8s',
  },
  { id: 'codex', label: 'Codex', available: false },
];

describe('agent CLI detection bridge', () => {
  it('accounts.overview reports installed CLIs from Rust instead of the stub', async () => {
    const o = await makeClient(async () => DETECTED).call('accounts.overview');
    const by = Object.fromEntries(o.clis.map((c) => [c.id, c]));
    expect(by.claude?.bin).toBe('C:/Users/PT GAR/.local/bin/claude.exe');
    expect(by.claude?.version).toBe('2.1.5 (Claude Code)');
    expect(by.agy?.bin).toContain('agy.exe');
    expect(by.agy?.error).toMatch(/timed out/);
    expect(by.codex?.bin).toBeNull();
  });

  it('app.info marks detected agents available', async () => {
    const info = await makeClient(async () => DETECTED).call('app.info');
    expect(Object.fromEntries(info.agents.map((a) => [a.id, a.available]))).toEqual({
      claude: true,
      agy: true,
      codex: false,
    });
  });

  it('falls back to "not installed" when detection itself fails', async () => {
    const o = await makeClient(async () => {
      throw new Error('ipc down');
    }).call('accounts.overview');
    expect(o.clis.every((c) => c.bin === null)).toBe(true);
  });

  it('parseAdapters ignores malformed rows', () => {
    const m = parseAdapters([null, 3, { id: 7 }, { id: 'claude', available: true, bin: 'x' }]);
    expect([...m.keys()]).toEqual(['claude']);
    expect(parseAdapters('nope').size).toBe(0);
  });
});
