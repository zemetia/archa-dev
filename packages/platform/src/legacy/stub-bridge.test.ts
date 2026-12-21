import { insertOpsFor } from '@archa/core';
import { RpcClient } from '@archa/protocol';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { resetLoggedStubs } from './not-available';
import { createStubBridge } from './stub-bridge';

describe('legacy stub bridge', () => {
  afterEach(() => {
    resetLoggedStubs();
    vi.restoreAllMocks();
  });

  it('returns cancelled or stage errors from stubbed preload methods and logs once per capability', async () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    const bridge = createStubBridge();

    expect(await bridge.showOpenDialog()).toBeNull();
    expect(await bridge.showOpenDialog()).toBeNull();
    expect(warn).toHaveBeenCalledTimes(1);

    expect(await bridge.exportPdf({} as never)).toEqual({
      error: 'PDF export is not available yet (stage 1)',
    });
    expect(await bridge.segment(new Uint8Array())).toEqual({
      error: 'Background removal is not available yet (stage 7)',
    });
    expect(await bridge.browser.ui('navigate', 'https://example.com')).toContain('stage 8');
  });

  it('provides an in-memory CoreTransport supporting workspace, doc ops, undo, and redo', async () => {
    const bridge = createStubBridge();
    const client = new RpcClient(await bridge.connectCore());

    const { active } = await client.call('workspace.restore', { project: null });
    expect(active).toBeTruthy();

    const docs = await client.call('workspace.list');
    expect(docs).toHaveLength(1);

    const { docId } = await client.call('doc.new', { name: 'Test Doc' });
    const snap = await client.call('doc.snapshot', { docId });
    expect(snap.data.meta.name).toBe('Test Doc');
    const rootId = snap.data.pages[0]?.rootId;
    if (!rootId) throw new Error('missing rootId');

    const inserted = insertOpsFor(
      { id: 'rect0001', type: 'rect', name: 'Box', x: 10, y: 20, width: 100, height: 80 },
      rootId,
    );
    const applied = await client.call('doc.apply', {
      docId,
      baseRevision: snap.revision,
      label: 'Add rect',
      ops: inserted.ops,
    });
    expect(applied.revision).toBe(1);
    expect((await client.call('doc.snapshot', { docId })).data.nodes[inserted.rootId]).toBeDefined();

    await client.call('doc.undo', { docId });
    expect((await client.call('doc.snapshot', { docId })).data.nodes[inserted.rootId]).toBeUndefined();

    await client.call('doc.redo', { docId });
    expect((await client.call('doc.snapshot', { docId })).data.nodes[inserted.rootId]).toBeDefined();

    await expect(
      client.call('chat.send', { docId, agent: 'claude', prompt: 'hi' }),
    ).rejects.toThrow(/stage 6/);
  });
});
