import { RpcClient } from '@archa/protocol';
import { describe, expect, it, vi } from 'vitest';
import type { AgentApi, DocumentsApi } from '../adapter';
import { createTauriCore, parseAdapters } from './tauri-core';

function makeClient(
  listAdapters: () => Promise<unknown>,
  probeAdapters: () => Promise<unknown> = async () => [],
) {
  const docsApi = { onChanged: vi.fn(() => () => {}) } as unknown as DocumentsApi;
  const agentApi = {
    onChanged: vi.fn(() => () => {}),
    onEvent: vi.fn(() => () => {}),
    listAdapters,
    probeAdapters,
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

  it('app.info never waits for the slow version probe', async () => {
    const pending = [
      { id: 'claude', label: 'Claude Code', available: true, bin: 'C:/x/claude.exe' },
    ];
    const probe = vi.fn(() => new Promise<unknown>(() => {})); // hangs forever
    const info = await makeClient(async () => pending, probe).call('app.info');
    expect(info.agents.find((a) => a.id === 'claude')?.available).toBe(true);
    expect(probe).toHaveBeenCalledTimes(1);
  });

  it('probes once in the background, then announces accounts.changed', async () => {
    const pending = [
      { id: 'claude', label: 'Claude Code', available: true, bin: 'C:/x/claude.exe' },
    ];
    let release: (v: unknown) => void = () => {};
    const probe = vi.fn(() => new Promise<unknown>((r) => (release = r)));
    const client = makeClient(async () => pending, probe);
    const changed = vi.fn();
    client.on('accounts.changed', changed);
    await client.call('app.info');
    await client.call('accounts.overview');
    expect(probe).toHaveBeenCalledTimes(1);
    expect(changed).not.toHaveBeenCalled();
    release([]);
    await new Promise((r) => setTimeout(r, 10));
    expect(changed).toHaveBeenCalledTimes(1);
  });

  it('app.info exposes a failed-to-run CLI as unavailable context', async () => {
    const info = await makeClient(async () => DETECTED).call('app.info');
    expect(info.agents.find((a) => a.id === 'agy')?.error).toMatch(/timed out/);
  });
});
