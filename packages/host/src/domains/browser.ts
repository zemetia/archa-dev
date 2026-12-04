import { DocumentError } from '@archa/core';
import type { BrowserCommand, BrowserReply } from '@archa/protocol';
import type { AgentExecutor } from '@archa/mcp';
import type { Connection, HostContext } from '../context';
import type { Routes } from '../router';

/**
 * The agent browser's pages live in the app's main process; the host reaches them through this
 * bridge (blueprint BROWSER, "Process path"). A headless host has none.
 */
export type BrowserBridge = (cmd: BrowserCommand, agent: string) => Promise<BrowserReply>;

/** Last path segment for `\` and `/` alike: a Windows download path reaching a POSIX host still names the layer. */
const fileName = (p: string) => p.split(/[\\/]/).pop() ?? p;

const noBrowser: BrowserBridge = () => Promise.reject(new Error('The browser needs the ArchaDev app (no main process in headless mode).'));

/** Whether a chat run may use the browser this turn (no run = a terminal agent: always). */
export type BrowserGate = (runId: string) => boolean;

export function browserRoutes(ctx: HostContext, executor: (conn: Connection) => AgentExecutor, bridge: BrowserBridge = noBrowser, allowed: BrowserGate = () => true): Routes {
  return {
    'agent.browser': async (cmd, conn) => {
      // Plan REASONING_AGENT → Speed: no web research before Build unless the person asked for it.
      if (conn.client.runId && !allowed(conn.client.runId)) throw new DocumentError('VALIDATION', 'The browser is off for this request: the person did not ask for research or name a site. Design from the request and the canvas; photos go in with image() or place_image.');
      const { text, png } = await bridge(cmd, conn.author.name ?? conn.author.id);
      const detail = (cmd.url ?? cmd.query ?? cmd.ref ?? cmd.selector ?? cmd.key ?? (cmd.text !== undefined ? `"${cmd.text.slice(0, 40)}"` : '')).slice(0, 120);
      ctx.log(ctx.session().id, conn.author, 'browser', `Browser · ${cmd.action}${detail ? ` ${detail}` : ''}`, [], conn.client.runId);
      // The canvas-ready copy of a download stays here; the agent gets the text and the preview.
      return { text, png };
    },
    'agent.placeImage': async ({ docId, url, ref, selector, capture, path, ...place }, conn) => {
      if (!url && !ref && !selector) throw new DocumentError('VALIDATION', 'place_image needs url (web address, data: URL or file path), or ref/selector of an image on the open browser page.');
      const s = ctx.session(docId);
      const { image } = await bridge({ action: 'download', url, ref, selector, capture, path }, conn.author.name ?? conn.author.id);
      if (!image?.embed) throw new DocumentError('VALIDATION', `ArchaDev cannot show ${image?.mime ?? 'that file'} on the canvas. Saved to ${image?.path ?? '?'} — use capture: true with the element on the browser page for a PNG.`);
      const r = await executor(conn).placeImage(s, image.embed, { ...place, name: place.name ?? fileName(image.path).replace(/(-\d+)?\.[^.]+$/, ''), naturalWidth: image.width || undefined, naturalHeight: image.height || undefined });
      if (r.ok) r.output.push(`Saved file: ${image.path} (${image.mime}, from ${image.source.slice(0, 200)})`);
      return r;
    },
  };
}
