import type { BrowserCommand, BrowserReply, CaptureManifest, CaptureRequest, MainBridgeResponse } from '@archa/protocol';

/*
 * The browser's pages live in the main process; the core host forwards agent calls there
 * over parentPort and waits for the answer (blueprint BROWSER, "Process path").
 */

const pending = new Map<number, { resolve: (r: BrowserReply) => void; reject: (e: Error) => void; timer: NodeJS.Timeout }>();
const captures = new Map<number, { resolve: (r: { manifest: CaptureManifest; dir: string }) => void; reject: (e: Error) => void; timer: NodeJS.Timeout }>();
let seq = 0;
let listening = false;

function listen() {
  if (listening) return;
  listening = true;
  process.parentPort.on('message', (e) => {
    const m = e.data as MainBridgeResponse;
    if (m?.type === 'capture-result') {
      const c = captures.get(m.id);
      if (!c) return;
      captures.delete(m.id);
      clearTimeout(c.timer);
      if (m.ok) c.resolve({ manifest: m.manifest, dir: m.dir });
      else c.reject(new Error(m.error));
      return;
    }
    if (m?.type !== 'browser-result') return;
    const p = pending.get(m.id);
    if (!p) return;
    pending.delete(m.id);
    clearTimeout(p.timer);
    if (m.ok) p.resolve(m.reply);
    else p.reject(new Error(m.error));
  });
}

/** Longest action is `wait` (60 s) or a slow page load (30 s); allow headroom. */
export function callBrowser(cmd: BrowserCommand, agent: string, project: string | null): Promise<BrowserReply> {
  if (!process.parentPort) return Promise.reject(new Error('The browser needs the ArchaDev app (no main process in headless mode).'));
  listen();
  const id = ++seq;
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => { pending.delete(id); reject(new Error('Browser did not answer within 90 s.')); }, 90_000);
    pending.set(id, { resolve, reject, timer });
    process.parentPort.postMessage({ type: 'browser', id, agent, project, cmd });
  });
}

/** A whole-page capture (blueprint BROWSER/05): slow sites, two viewports and their pictures — up to 3 minutes. */
export function callCapture(req: CaptureRequest): Promise<{ manifest: CaptureManifest; dir: string }> {
  if (!process.parentPort) return Promise.reject(new Error('capture needs the ArchaDev app (no main process in headless mode).'));
  listen();
  const id = ++seq;
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => { captures.delete(id); reject(new Error('The capture did not finish within 3 minutes.')); }, 180_000);
    captures.set(id, { resolve, reject, timer });
    process.parentPort.postMessage({ type: 'capture', id, req });
  });
}
