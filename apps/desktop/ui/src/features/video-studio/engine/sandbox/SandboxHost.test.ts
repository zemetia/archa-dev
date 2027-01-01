import { describe, expect, it } from 'vitest';
import { PendingRequests, resolveRuntimeUrl } from './SandboxHost';

describe('resolveRuntimeUrl', () => {
  it('resolves relative URLs against the parent page href', () => {
    expect(resolveRuntimeUrl('/assets/runtime.js', 'http://localhost:1420/index.html')).toBe(
      'http://localhost:1420/assets/runtime.js',
    );
  });

  it('preserves absolute URLs', () => {
    expect(
      resolveRuntimeUrl('http://127.0.0.1:1420/runtime.js', 'http://localhost:1420/'),
    ).toBe('http://127.0.0.1:1420/runtime.js');
  });
});

describe('PendingRequests', () => {
  it('matches loadShot replies by shotId', async () => {
    const pending = new PendingRequests();
    const p = pending.trackLoad('shot-1');
    expect(pending.settle({ type: 'loaded', shotId: 'other' })).toBe(false);
    expect(pending.settle({ type: 'loaded', shotId: 'shot-1' })).toBe(true);
    await expect(p).resolves.toBeUndefined();
  });

  it('rejects pending load on load/setup error', async () => {
    const pending = new PendingRequests();
    const p = pending.trackLoad('shot-1');
    expect(
      pending.settle({ type: 'error', stage: 'setup', message: 'boom' }),
    ).toBe(true);
    await expect(p).rejects.toThrow('boom');
  });

  it('matches probe and render replies by numeric id', async () => {
    const pending = new PendingRequests();
    const probeId = pending.allocateId();
    const renderId = pending.allocateId();
    const probePromise = pending.trackProbe(probeId);
    const renderPromise = pending.trackRender(renderId);

    const buf = new ArrayBuffer(4);
    expect(pending.settle({ type: 'probed', id: probeId, deterministic: true })).toBe(true);
    expect(pending.settle({ type: 'rendered', id: renderId, buffer: buf })).toBe(true);

    await expect(probePromise).resolves.toBe(true);
    await expect(renderPromise).resolves.toBe(buf);
  });

  it('rejects matching render on error with id', async () => {
    const pending = new PendingRequests();
    const id = pending.allocateId();
    const p = pending.trackRender(id);
    expect(pending.settle({ type: 'error', id, stage: 'render', message: 'bad frame' })).toBe(true);
    await expect(p).rejects.toThrow('bad frame');
  });

  it('rejects all pending requests on rejectAll', async () => {
    const pending = new PendingRequests();
    const pLoad = pending.trackLoad('s');
    const pProbe = pending.trackProbe(pending.allocateId());
    const pRender = pending.trackRender(pending.allocateId());
    pending.rejectAll(new Error('disposed'));
    await expect(pLoad).rejects.toThrow('disposed');
    await expect(pProbe).rejects.toThrow('disposed');
    await expect(pRender).rejects.toThrow('disposed');
  });
});
