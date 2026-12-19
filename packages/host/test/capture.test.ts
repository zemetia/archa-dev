import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import type { CaptureManifest, ExecuteResult } from '@archa/protocol';
import type { CaptureBridge } from '../src/domains/capture';
import { newHost } from './helpers';

/* capture / import_capture in the core host (blueprint BROWSER/05), with a fake main-process capture. */

let home: string;
let cap: string;
beforeEach(() => {
  home = mkdtempSync(join(tmpdir(), 'archa-cap-'));
  process.env.ARCHA_HOME = home;
  cap = join(home, 'fake-capture');
  mkdirSync(join(cap, 'sections'), { recursive: true });
  mkdirSync(join(cap, 'assets'), { recursive: true });
  // 1×1 PNG
  const png = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==', 'base64');
  writeFileSync(join(cap, 'sections', 'desktop-01-hero.png'), png);
  writeFileSync(join(cap, 'sections', 'mobile-01-hero.png'), png);
  writeFileSync(join(cap, 'assets', 'logo.png'), png);
  writeFileSync(join(cap, 'desktop-preview.jpg'), png);
  writeFileSync(join(cap, 'sections', 'desktop-01.html'), '<section><h1>Find your accent</h1></section>');
  writeFileSync(join(cap, 'copy.json'), JSON.stringify([{ section: 0, name: 'Hero', items: [{ tag: 'h1', text: 'Find your accent with us' }, { tag: 'a', text: 'Book a call', href: 'https://wa.me/1' }] }]));
  writeFileSync(join(cap, 'layout-desktop.json'), JSON.stringify({
    k: 'box', tag: 'body', x: 0, y: 0, w: 1440, h: 700, fills: [], strokes: [], sides: {}, effects: [], radius: 0, opacity: 1, clip: false, children: [
      { k: 'text', x: 180, y: 200, w: 600, h: 84, text: 'Find your accent with us', font: 'geistSans', size: 72, weight: 600, lh: 1.15, ls: -2, color: '#0a0a0a', align: 'left', lines: 1, spans: [] },
      { k: 'img', x: 180, y: 40, w: 32, h: 32, src: 'https://axen.software/logo.png', fit: 'fit', radius: 0, opacity: 1, alt: 'Axen' },
    ],
  }));
  writeFileSync(join(cap, 'manifest.json'), JSON.stringify(manifest));
});
afterEach(() => {
  delete process.env.ARCHA_HOME;
  rmSync(home, { recursive: true, force: true });
});

const view = (width: number) => ({ width, height: 700, full: ['desktop-full.jpg'], tileHeight: 16000, background: '#ffffff', sections: [{ i: 0, name: 'Hero', tag: 'section', path: 'body > section:nth-child(1)', y: 0, h: 700, shot: `sections/${width > 500 ? 'desktop' : 'mobile'}-01-hero.png`, copy: 2 }] });
const manifest: CaptureManifest = {
  url: 'https://axen.software/en', finalUrl: 'https://axen.software/en', title: 'Axen', capturedAt: '2026-12-04T00:00:00.000Z',
  ms: { desktop: 9000, mobile: 9200, assets: 40, total: 9400 },
  viewports: { desktop: view(1440), mobile: view(390) },
  tokens: { colors: [{ use: 'bg', hex: '#ffffff', weight: 9 }, { use: 'text', hex: '#0a0a0a', weight: 5 }], background: '#ffffff', text: '#0a0a0a', fonts: [{ family: 'geistSans', weight: 600, chars: 20 }], typeScale: [{ size: 72, chars: 20 }], containers: [{ width: 1080, uses: 2 }], radii: [], gaps: [], cssVariables: {} },
  fonts: [], assets: [{ url: 'https://axen.software/logo.png', file: 'assets/logo.png' }], stylesheets: [], truncated: false,
};

const conn = { id: 'c1', author: { kind: 'agent' as const, id: 'a', name: 'Test' }, client: { kind: 'mcp' as const, name: 't' } };

describe('capture tools in the host', () => {
  it('answers capture with tokens, sections and exact copy, and copies the capture into the document', async () => {
    const calls: string[] = [];
    const bridge: CaptureBridge = async (req) => { calls.push(req.url); return { manifest, dir: cap }; };
    const ws = newHost({ capture: bridge });
    const call = ws.handlers['agent.capture'] as unknown as (p: unknown, c: unknown) => Promise<{ text: string; images: Array<{ label: string }> }>;
    const r = await call({ url: 'axen.software/en#top' }, conn);
    expect(calls).toEqual(['https://axen.software/en']);
    expect(r.text).toContain('Captured https://axen.software/en "Axen"');
    expect(r.text).toContain('geistSans 600 (= bundled "Geist")');
    expect(r.text).toContain('[1] Find your accent with us | Book a call');
    expect(r.text).toMatch(/1\. Hero — y 0–700 · mobile 0–700/);
    expect(r.images.map((i) => i.label)).toEqual([expect.stringContaining('Whole page · desktop')]);
    const folder = /Reference folder: (.+)/.exec(r.text)![1]!;
    expect(existsSync(join(folder, 'manifest.json'))).toBe(true);

    const sec = await call({ url: 'https://axen.software/en', section: 1 }, conn);
    expect(sec.text).toContain('h1: Find your accent with us');
    expect(sec.text).toContain('a: Book a call → https://wa.me/1');
    expect(sec.text).toContain('<section><h1>Find your accent</h1></section>');
    expect(sec.images).toHaveLength(2);
    await expect(call({ url: 'https://axen.software/en', section: 9 }, conn)).rejects.toThrow(/has 1 sections/);
  });

  it('imports a captured section as layers with the downloaded picture and a bundled font', async () => {
    const ws = newHost({ capture: async () => ({ manifest, dir: cap }) });
    const r = await (ws.handlers['agent.importCapture'] as unknown as (p: unknown, c: unknown) => Promise<ExecuteResult>)({ url: 'https://axen.software/en', section: 1, x: 0, y: 0 }, conn);
    expect(r.ok).toBe(true);
    if (!r.ok) return;
    const s = ws.ctx.session();
    const root = s.doc.require(r.created[0]!.id);
    expect(root).toMatchObject({ type: 'frame', name: 'Axen · Hero (desktop)', width: 1440, height: 700 });
    const kids = s.doc.children(root.id);
    expect(kids.find((n) => n.type === 'text')).toMatchObject({ text: 'Find your accent with us', fontFamily: 'Geist', fontSize: 72, x: 180, y: 200 });
    const img = kids.find((n) => n.type === 'image') as { src: string } | undefined;
    expect(img?.src).toMatch(/^asset:images\//);
    expect(r.output.join('\n')).toContain('1 texts, 1 pictures');
  });

  it('says capture needs the app when there is no main process', async () => {
    const ws = newHost();
    await expect((ws.handlers['agent.capture'] as unknown as (p: unknown, c: unknown) => Promise<unknown>)({ url: 'https://example.com' }, conn)).rejects.toThrow(/needs the ArchaDev app/);
  });
});
