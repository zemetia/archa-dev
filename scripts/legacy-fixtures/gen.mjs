import fs from 'node:fs';
import { createRequire } from 'node:module';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import zlib from 'node:zlib';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const NEW_REPO = path.resolve(__dirname, '../..');
const OLD_REPO = path.resolve(process.env.OLD_REPO || 'D:/Project/ArchaDev/archa-dev');
const OUT_DIR = path.join(NEW_REPO, 'crates/common/archa-storage/tests/fixtures/legacy');

// Fixed local-midnight timestamp (>= 1980 for DOS ZIP headers) so zipSync is byte-deterministic.
const FIXED_MTIME = new Date(2025, 0, 1, 0, 0, 0, 0);
const FIXED_TIME_MS = FIXED_MTIME.getTime();
const FIXED_MSG_TS = 1735689600000;

function withFixedClock(fn) {
  const realNow = Date.now;
  Date.now = () => FIXED_TIME_MS;
  try {
    return fn();
  } finally {
    Date.now = realNow;
  }
}

function buildWorkspaceAliases(oldRepo) {
  const packagesDir = path.join(oldRepo, 'packages');
  const aliases = {};
  for (const entry of fs.readdirSync(packagesDir, { withFileTypes: true })) {
    if (!entry.isDirectory()) continue;
    const pkgJsonPath = path.join(packagesDir, entry.name, 'package.json');
    if (!fs.existsSync(pkgJsonPath)) continue;
    const pkg = JSON.parse(fs.readFileSync(pkgJsonPath, 'utf8'));
    if (!pkg.name) continue;
    const mainRel = pkg.main || './src/index.ts';
    aliases[pkg.name] = path.resolve(packagesDir, entry.name, mainRel);
  }
  return aliases;
}

async function loadOldArchaModule(oldRepo) {
  const requireFromOld = createRequire(path.join(oldRepo, 'package.json'));
  const esbuild = requireFromOld('esbuild');
  const alias = buildWorkspaceAliases(oldRepo);
  const outFile = path.join(os.tmpdir(), `archa-legacy-formats-${process.pid}.mjs`);

  try {
    await esbuild.build({
      stdin: {
        contents: [
          `export * from './packages/formats/src/archa.ts';`,
          `export * from '@archa/schema';`,
          `export { newId } from './packages/schema/src/ids.ts';`,
          `export { zipSync, unzipSync, strToU8, strFromU8 } from 'fflate';`,
        ].join('\n'),
        resolveDir: oldRepo,
        sourcefile: path.join(oldRepo, '__legacy_fixture_entry__.ts'),
        loader: 'ts',
      },
      absWorkingDir: oldRepo,
      bundle: true,
      platform: 'node',
      format: 'esm',
      target: 'node22',
      alias,
      outfile: outFile,
      logLevel: 'silent',
    });

    return await import(pathToFileURL(outFile).href);
  } finally {
    fs.rmSync(outFile, { force: true });
  }
}

// Deterministic CRC32 for PNG chunks.
const CRC_TABLE = (() => {
  const t = new Uint32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) {
      c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    }
    t[n] = c >>> 0;
  }
  return t;
})();

function crc32(buf) {
  let c = 0xffffffff;
  for (let i = 0; i < buf.length; i++) {
    c = CRC_TABLE[(c ^ buf[i]) & 0xff] ^ (c >>> 8);
  }
  return (c ^ 0xffffffff) >>> 0;
}

function pngChunk(type, data) {
  const typeBuf = Buffer.from(type, 'ascii');
  const lenBuf = Buffer.alloc(4);
  lenBuf.writeUInt32BE(data.length, 0);
  const body = Buffer.concat([typeBuf, data]);
  const crcBuf = Buffer.alloc(4);
  crcBuf.writeUInt32BE(crc32(body), 0);
  return Buffer.concat([lenBuf, body, crcBuf]);
}

function makeTinyPng(width = 8, height = 8) {
  const signature = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(width, 0);
  ihdr.writeUInt32BE(height, 4);
  ihdr[8] = 8; // bit depth
  ihdr[9] = 6; // RGBA
  ihdr[10] = 0; // compression
  ihdr[11] = 0; // filter
  ihdr[12] = 0; // interlace

  const stride = 1 + width * 4;
  const raw = Buffer.alloc(stride * height);
  for (let y = 0; y < height; y++) {
    const rowStart = y * stride;
    raw[rowStart] = 0; // filter type 0
    for (let x = 0; x < width; x++) {
      const px = rowStart + 1 + x * 4;
      const checker = (x + y) % 2 === 0;
      raw[px] = checker ? 68 : 238;
      raw[px + 1] = checker ? 132 : 210;
      raw[px + 2] = checker ? 96 : 164;
      raw[px + 3] = 255;
    }
  }

  const idat = zlib.deflateSync(raw, { level: 9 });
  return Buffer.concat([
    signature,
    pngChunk('IHDR', ihdr),
    pngChunk('IDAT', idat),
    pngChunk('IEND', Buffer.alloc(0)),
  ]);
}

function assertFixedIds(doc) {
  const idPattern = /^[0-9a-zA-Z]{10}$/;
  const check = (label, id) => {
    if (!idPattern.test(id)) {
      throw new Error(`Expected 10-char nanoid-style id for ${label}, got "${id}"`);
    }
  };
  check('meta.id', doc.meta.id);
  for (const p of doc.pages) {
    check(`page ${p.id}`, p.id);
    check(`page.rootId ${p.rootId}`, p.rootId);
  }
  for (const id of Object.keys(doc.nodes)) check(`node ${id}`, id);
  for (const v of doc.variables ?? []) check(`variable ${v.id}`, v.id);
  for (const c of doc.comments ?? []) {
    check(`comment ${c.id}`, c.id);
    for (const m of c.messages) check(`message ${m.id}`, m.id);
  }
}

function buildAllNodesDoc(formatVersion) {
  const brandColor = { l: 0.62, c: 0.16, h: 42, a: 1 };
  const doc = {
    meta: {
      id: 'doc0all001',
      name: 'Acme Coffee Co. — Spring Menu',
      formatVersion,
      createdWith: 'archadev',
    },
    pages: [{ id: 'pg0spring1', name: 'Spring Menu', rootId: 'nd0page001' }],
    variables: [
      { id: 'var0color1', name: 'color/brand', type: 'color', value: brandColor },
      { id: 'var0num001', name: 'radius/card', type: 'number', value: 16 },
      { id: 'var0str001', name: 'copy/season', type: 'string', value: 'Spring Menu' },
    ],
    comments: [
      {
        id: 'cmt0node01',
        nodeId: 'nd0text001',
        x: 24,
        y: -12,
        resolved: true,
        messages: [
          {
            id: 'msg0000001',
            author: 'Designer',
            text: 'Adjusted tracking for curved display title.',
            ts: FIXED_MSG_TS,
          },
          {
            id: 'msg0000002',
            author: 'Reviewer',
            text: 'Looks balanced and legible.',
            ts: FIXED_MSG_TS + 60_000,
          },
        ],
      },
      {
        id: 'cmt0free01',
        nodeId: null,
        x: 960,
        y: 120,
        resolved: false,
        messages: [
          {
            id: 'msg0000003',
            author: 'Reviewer',
            text: 'Check margin before print export.',
            ts: FIXED_MSG_TS + 120_000,
          },
        ],
      },
    ],
    nodes: {
      nd0page001: {
        id: 'nd0page001',
        type: 'page',
        name: 'Spring Menu',
        parentId: null,
        children: [
          'nd0frame01',
          'nd0group01',
          'nd0rect001',
          'nd0poly001',
          'nd0path001',
          'nd0img0001',
          'nd0img0002',
          'nd0stick01',
          'nd0embed01',
          'nd0conn001',
          'nd0conn002',
        ],
      },
      nd0frame01: {
        id: 'nd0frame01',
        type: 'frame',
        name: 'Hero Board',
        parentId: 'nd0page001',
        x: 40,
        y: 40,
        width: 520,
        height: 340,
        layout: 'row',
        gap: 16,
        padding: { top: 24, right: 24, bottom: 24, left: 24 },
        align: 'center',
        justify: 'space-around',
        wrap: 3,
        lineGap: 12,
        cornerRadius: 16,
        clip: true,
        fills: [
          { type: 'solid', color: brandColor, visible: true },
          {
            type: 'linear-gradient',
            angle: 135,
            visible: true,
            stops: [
              { position: 0, color: { l: 0.96, c: 0.02, h: 75, a: 0.9 } },
              { position: 1, color: { l: 0.86, c: 0.06, h: 55, a: 0.6 } },
            ],
          },
        ],
        strokes: [{ color: { l: 0.35, c: 0.06, h: 45, a: 1 }, width: 2, align: 'inside', visible: true }],
        effects: [
          { type: 'drop-shadow', x: 0, y: 8, blur: 16, color: { l: 0.2, c: 0.02, h: 45, a: 0.25 }, visible: true },
          { type: 'inner-shadow', x: 0, y: 2, blur: 6, color: { l: 1, c: 0, h: 0, a: 0.4 }, visible: true },
          { type: 'layer-blur', radius: 2, visible: false },
          { type: 'background-blur', radius: 12, visible: true },
        ],
        bindings: { 'fills.0.color': 'var0color1' },
        meta: { section: 'hero', specs: { columns: 3, theme: 'spring' } },
        children: ['nd0text001', 'nd0rect002', 'nd0rect003'],
      },
      nd0text001: {
        id: 'nd0text001',
        type: 'text',
        name: 'Headline',
        parentId: 'nd0frame01',
        x: 24,
        y: 24,
        width: 240,
        height: 96,
        rotation: 15,
        text: 'Spring Menu\nIced Matcha',
        fontFamily: 'Inter',
        fontSize: 24,
        fontWeight: 600,
        lineHeight: 1.3,
        letterSpacing: 1.5,
        textAlign: 'left',
        textSizing: 'auto-height',
        fontStyle: 'italic',
        underline: false,
        strikethrough: false,
        textCase: 'title',
        list: 'bullet',
        textEffect: {
          type: 'neon',
          color: { l: 0.72, c: 0.2, h: 145, a: 1 },
          spread: 60,
          intensity: 80,
        },
        curve: 30,
        fills: [{ type: 'solid', color: { l: 0.22, c: 0.03, h: 45, a: 1 }, visible: true }],
        spans: [
          {
            start: 0,
            end: 6,
            fills: [{ type: 'solid', color: { l: 0.55, c: 0.18, h: 145, a: 1 }, visible: true }],
            fontWeight: 700,
            underline: true,
          },
          {
            start: 7,
            end: 11,
            fills: [{ type: 'solid', color: { l: 0.35, c: 0.1, h: 45, a: 1 }, visible: true }],
            fontWeight: 500,
          },
        ],
      },
      nd0rect002: {
        id: 'nd0rect002',
        type: 'rect',
        name: 'Flex Swatch',
        parentId: 'nd0frame01',
        x: 280,
        y: 24,
        width: 120,
        height: 64,
        opacity: 0.75,
        sizing: { horizontal: 'fill', vertical: 'hug' },
        cornerRadius: 8,
        fills: [{ type: 'solid', color: { l: 0.85, c: 0.08, h: 130, a: 1 }, visible: true }],
      },
      nd0rect003: {
        id: 'nd0rect003',
        type: 'rect',
        name: 'Corner Badge',
        parentId: 'nd0frame01',
        x: 420,
        y: 16,
        width: 64,
        height: 32,
        locked: true,
        opacity: 0.9,
        absolute: true,
        cornerRadius: 6,
        fills: [{ type: 'solid', color: { l: 0.78, c: 0.14, h: 65, a: 1 }, visible: true }],
      },
      nd0group01: {
        id: 'nd0group01',
        type: 'group',
        name: 'Orbit Badges',
        parentId: 'nd0page001',
        x: 40,
        y: 420,
        width: 220,
        height: 120,
        children: ['nd0elli001', 'nd0rect004'],
      },
      nd0elli001: {
        id: 'nd0elli001',
        type: 'ellipse',
        name: 'Seal Circle',
        parentId: 'nd0group01',
        x: 0,
        y: 0,
        width: 100,
        height: 100,
        fills: [{ type: 'solid', color: { l: 0.75, c: 0.12, h: 150, a: 1 }, visible: true }],
        strokes: [{ color: { l: 0.3, c: 0.05, h: 150, a: 1 }, width: 2, align: 'center', visible: true }],
      },
      nd0rect004: {
        id: 'nd0rect004',
        type: 'rect',
        name: 'Hidden Draft Box',
        parentId: 'nd0group01',
        x: 120,
        y: 10,
        width: 100,
        height: 80,
        visible: false,
        locked: true,
        opacity: 0.4,
        cornerRadius: 4,
        fills: [{ type: 'solid', color: { l: 0.5, c: 0.02, h: 0, a: 1 }, visible: true }],
      },
      nd0rect001: {
        id: 'nd0rect001',
        type: 'rect',
        name: 'Pattern Card',
        parentId: 'nd0page001',
        x: 600,
        y: 40,
        width: 160,
        height: 120,
        cornerRadius: 12,
        fills: [
          {
            type: 'radial-gradient',
            center: { x: 0.5, y: 0.5 },
            radius: { x: 0.6, y: 0.6 },
            visible: true,
            stops: [
              { position: 0, color: { l: 0.95, c: 0.04, h: 80, a: 1 } },
              { position: 1, color: { l: 0.78, c: 0.1, h: 55, a: 1 } },
            ],
          },
          {
            type: 'image',
            src: 'asset:images/hero.png',
            fit: 'tile',
            scale: 2,
            opacity: 0.5,
            visible: true,
          },
        ],
      },
      nd0poly001: {
        id: 'nd0poly001',
        type: 'polygon',
        name: 'Hexagon Stamp',
        parentId: 'nd0page001',
        x: 900,
        y: 200,
        width: 120,
        height: 120,
        sides: 6,
        fills: [{ type: 'solid', color: { l: 0.82, c: 0.11, h: 35, a: 1 }, visible: true }],
      },
      nd0path001: {
        id: 'nd0path001',
        type: 'path',
        name: 'Leaf Icon',
        parentId: 'nd0page001',
        x: 300,
        y: 420,
        width: 80,
        height: 80,
        d: 'M 0 20 L 40 0 Q 80 20 80 60 C 80 80 40 80 0 60 Z M 20 35 L 60 35 L 40 55 Z',
        viewBox: { x: 0, y: 0, width: 80, height: 80 },
        fillRule: 'evenodd',
        lineCap: 'square',
        lineJoin: 'bevel',
        fills: [{ type: 'solid', color: { l: 0.58, c: 0.15, h: 145, a: 1 }, visible: true }],
        strokes: [{ color: { l: 0.25, c: 0.06, h: 145, a: 1 }, width: 2, align: 'center', visible: true }],
      },
      nd0img0001: {
        id: 'nd0img0001',
        type: 'image',
        name: 'Hero Asset Photo',
        parentId: 'nd0page001',
        x: 420,
        y: 420,
        width: 160,
        height: 120,
        src: 'asset:images/hero.png',
        fit: 'fit',
        cornerRadius: 8,
      },
      nd0img0002: {
        id: 'nd0img0002',
        type: 'image',
        name: 'Remote Menu Photo',
        parentId: 'nd0page001',
        x: 620,
        y: 420,
        width: 160,
        height: 120,
        src: 'https://example.com/spring-latte.png',
        fit: 'crop',
        cornerRadius: 4,
      },
      nd0stick01: {
        id: 'nd0stick01',
        type: 'sticky',
        name: 'Barista Note',
        parentId: 'nd0page001',
        x: 820,
        y: 420,
        width: 180,
        height: 140,
        text: 'Feature iced oat matcha at top of Spring menu.',
        fontSize: 15,
        fills: [{ type: 'solid', color: { l: 0.93, c: 0.12, h: 95, a: 1 }, visible: true }],
      },
      nd0embed01: {
        id: 'nd0embed01',
        type: 'embed',
        name: 'Menu Preview Embed',
        parentId: 'nd0page001',
        x: 40,
        y: 580,
        width: 320,
        height: 200,
        url: 'https://example.com',
        cornerRadius: 12,
      },
      nd0conn001: {
        id: 'nd0conn001',
        type: 'connector',
        name: 'Card to Hex Flow',
        parentId: 'nd0page001',
        x: 760,
        y: 100,
        width: 140,
        height: 160,
        start: { nodeId: 'nd0rect001', side: 'right', x: 760, y: 100 },
        end: { nodeId: 'nd0poly001', side: 'left', x: 900, y: 260 },
        routing: 'elbow',
        cornerRadius: 8,
        startCap: 'dot',
        endCap: 'arrow',
        strokes: [{ color: { l: 0.35, c: 0.04, h: 250, a: 1 }, width: 2, align: 'center', visible: true }],
        points: [
          { x: 0, y: 0 },
          { x: 70, y: 0 },
          { x: 70, y: 160 },
          { x: 140, y: 160 },
        ],
      },
      nd0conn002: {
        id: 'nd0conn002',
        type: 'connector',
        name: 'Free Callout Line',
        parentId: 'nd0page001',
        x: 600,
        y: 240,
        width: 220,
        height: 80,
        start: { nodeId: null, side: 'auto', x: 600, y: 240 },
        end: { nodeId: null, side: 'auto', x: 820, y: 320 },
        routing: 'straight',
        startCap: 'none',
        endCap: 'arrow',
        strokes: [{ color: { l: 0.45, c: 0.08, h: 30, a: 1 }, width: 2, align: 'center', visible: true }],
        points: [
          { x: 0, y: 0 },
          { x: 220, y: 80 },
        ],
      },
    },
  };
  assertFixedIds(doc);
  return doc;
}

function buildDeckDoc(formatVersion) {
  const slideFill = [{ type: 'solid', color: { l: 0.98, c: 0.01, h: 90, a: 1 }, visible: true }];
  const panelFill = [{ type: 'solid', color: { l: 0.93, c: 0.02, h: 240, a: 1 }, visible: true }];
  const accentFill = [{ type: 'solid', color: { l: 0.58, c: 0.14, h: 250, a: 1 }, visible: true }];
  const inkFill = [{ type: 'solid', color: { l: 0.2, c: 0.02, h: 250, a: 1 }, visible: true }];

  const doc = {
    meta: {
      id: 'doc0deck01',
      name: 'Quarterly Product Deck',
      formatVersion,
      createdWith: 'archadev',
    },
    pages: [
      { id: 'pg0deck001', name: 'Cover', rootId: 'nd0dkpg001' },
      { id: 'pg0deck002', name: 'Slides', rootId: 'nd0dkpg002' },
    ],
    variables: [],
    comments: [],
    nodes: {
      nd0dkpg001: {
        id: 'nd0dkpg001',
        type: 'page',
        name: 'Cover',
        parentId: null,
        children: ['nd0dkcvr01'],
      },
      nd0dkcvr01: {
        id: 'nd0dkcvr01',
        type: 'frame',
        name: 'Cover Slide',
        parentId: 'nd0dkpg001',
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
        fills: slideFill,
        children: ['nd0dkcvr02'],
      },
      nd0dkcvr02: {
        id: 'nd0dkcvr02',
        type: 'text',
        name: 'Deck Title',
        parentId: 'nd0dkcvr01',
        x: 160,
        y: 440,
        width: 960,
        height: 120,
        text: 'Acme Coffee Co. — Q2 Overview',
        fontSize: 64,
        fontWeight: 700,
        fills: inkFill,
      },
      nd0dkpg002: {
        id: 'nd0dkpg002',
        type: 'page',
        name: 'Slides',
        parentId: null,
        children: ['nd0dks1000', 'nd0dks2000', 'nd0dks3000'],
      },
      nd0dks1000: {
        id: 'nd0dks1000',
        type: 'frame',
        name: 'Slide 1',
        parentId: 'nd0dkpg002',
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
        fills: slideFill,
        children: ['nd0dks1p01', 'nd0dks1t01'],
      },
      nd0dks1p01: {
        id: 'nd0dks1p01',
        type: 'frame',
        name: 'Agenda Card',
        parentId: 'nd0dks1000',
        x: 120,
        y: 260,
        width: 1680,
        height: 680,
        cornerRadius: 16,
        fills: panelFill,
        children: ['nd0dks1r01', 'nd0dks1t02'],
      },
      nd0dks1r01: {
        id: 'nd0dks1r01',
        type: 'rect',
        name: 'Accent Bar',
        parentId: 'nd0dks1p01',
        x: 48,
        y: 48,
        width: 120,
        height: 12,
        cornerRadius: 6,
        fills: accentFill,
      },
      nd0dks1t02: {
        id: 'nd0dks1t02',
        type: 'text',
        name: 'Agenda Body',
        parentId: 'nd0dks1p01',
        x: 48,
        y: 96,
        width: 1200,
        height: 160,
        text: '1. Seasonal menu lineup\n2. Storefront signage\n3. Packaging refresh',
        fontSize: 32,
        fills: inkFill,
      },
      nd0dks1t01: {
        id: 'nd0dks1t01',
        type: 'text',
        name: 'Slide 1 Heading',
        parentId: 'nd0dks1000',
        x: 120,
        y: 120,
        width: 800,
        height: 72,
        text: 'Agenda',
        fontSize: 48,
        fontWeight: 700,
        fills: inkFill,
      },
      nd0dks2000: {
        id: 'nd0dks2000',
        type: 'frame',
        name: 'Slide 2',
        parentId: 'nd0dkpg002',
        x: 2040,
        y: 0,
        width: 1920,
        height: 1080,
        fills: slideFill,
        children: ['nd0dks2p01', 'nd0dks2t01'],
      },
      nd0dks2p01: {
        id: 'nd0dks2p01',
        type: 'frame',
        name: 'Metrics Grid',
        parentId: 'nd0dks2000',
        x: 120,
        y: 260,
        width: 1680,
        height: 680,
        layout: 'row',
        gap: 32,
        padding: { top: 32, right: 32, bottom: 32, left: 32 },
        fills: panelFill,
        children: ['nd0dks2r01', 'nd0dks2t02'],
      },
      nd0dks2r01: {
        id: 'nd0dks2r01',
        type: 'rect',
        name: 'Metric Tile',
        parentId: 'nd0dks2p01',
        x: 32,
        y: 32,
        width: 480,
        height: 320,
        cornerRadius: 12,
        fills: accentFill,
      },
      nd0dks2t02: {
        id: 'nd0dks2t02',
        type: 'text',
        name: 'Metric Summary',
        parentId: 'nd0dks2p01',
        x: 544,
        y: 32,
        width: 900,
        height: 120,
        text: 'Spring beverages account for 38% of morning orders.',
        fontSize: 32,
        fills: inkFill,
      },
      nd0dks2t01: {
        id: 'nd0dks2t01',
        type: 'text',
        name: 'Slide 2 Heading',
        parentId: 'nd0dks2000',
        x: 120,
        y: 120,
        width: 800,
        height: 72,
        text: 'Highlights',
        fontSize: 48,
        fontWeight: 700,
        fills: inkFill,
      },
      nd0dks3000: {
        id: 'nd0dks3000',
        type: 'frame',
        name: 'Slide 3',
        parentId: 'nd0dkpg002',
        x: 4080,
        y: 0,
        width: 1920,
        height: 1080,
        fills: slideFill,
        children: ['nd0dks3p01', 'nd0dks3t01'],
      },
      nd0dks3p01: {
        id: 'nd0dks3p01',
        type: 'frame',
        name: 'Next Steps Panel',
        parentId: 'nd0dks3000',
        x: 120,
        y: 260,
        width: 1680,
        height: 680,
        fills: panelFill,
        children: ['nd0dks3r01', 'nd0dks3t02'],
      },
      nd0dks3r01: {
        id: 'nd0dks3r01',
        type: 'rect',
        name: 'Timeline Block',
        parentId: 'nd0dks3p01',
        x: 48,
        y: 48,
        width: 1584,
        height: 180,
        cornerRadius: 8,
        fills: accentFill,
      },
      nd0dks3t02: {
        id: 'nd0dks3t02',
        type: 'text',
        name: 'Next Steps Copy',
        parentId: 'nd0dks3p01',
        x: 48,
        y: 264,
        width: 1400,
        height: 100,
        text: 'Finalize print proofs and schedule café rollout.',
        fontSize: 32,
        fills: inkFill,
      },
      nd0dks3t01: {
        id: 'nd0dks3t01',
        type: 'text',
        name: 'Slide 3 Heading',
        parentId: 'nd0dks3000',
        x: 120,
        y: 120,
        width: 800,
        height: 72,
        text: 'Next Steps',
        fontSize: 48,
        fontWeight: 700,
        fills: inkFill,
      },
    },
  };
  assertFixedIds(doc);
  return doc;
}

function buildLegacyV1Doc(formatVersion) {
  const doc = {
    meta: {
      id: 'doc0legv10',
      name: 'Legacy Flyer v1',
      formatVersion,
      createdWith: 'archadev',
    },
    pages: [{ id: 'pg0legv101', name: 'Page 1', rootId: 'nd0v1page1' }],
    variables: [],
    comments: [],
    nodes: {
      nd0v1page1: {
        id: 'nd0v1page1',
        type: 'page',
        name: 'Page 1',
        parentId: null,
        children: ['nd0v1frm01'],
      },
      nd0v1frm01: {
        id: 'nd0v1frm01',
        type: 'frame',
        name: 'Poster Frame',
        parentId: 'nd0v1page1',
        x: 80,
        y: 80,
        width: 600,
        height: 400,
        fills: [{ type: 'solid', color: { l: 0.96, c: 0.02, h: 85, a: 1 }, visible: true }],
        effects: [{ type: 'drop-shadow', x: 0, y: 4, blur: 12, color: { l: 0.15, c: 0.01, h: 0, a: 0.2 }, visible: true }],
        children: ['nd0v1rct01', 'nd0v1txt01'],
      },
      nd0v1rct01: {
        id: 'nd0v1rct01',
        type: 'rect',
        name: 'Banner Box',
        parentId: 'nd0v1frm01',
        x: 40,
        y: 40,
        width: 520,
        height: 120,
        cornerRadius: 8,
        fills: [{ type: 'solid', color: { l: 0.65, c: 0.14, h: 38, a: 1 }, visible: true }],
      },
      nd0v1txt01: {
        id: 'nd0v1txt01',
        type: 'text',
        name: 'Poster Title',
        parentId: 'nd0v1frm01',
        x: 40,
        y: 200,
        width: 480,
        height: 60,
        text: 'Acme Roasters Opening',
        fontSize: 32,
        fontWeight: 700,
        fills: [{ type: 'solid', color: { l: 0.2, c: 0.02, h: 38, a: 1 }, visible: true }],
      },
    },
  };
  assertFixedIds(doc);
  return doc;
}

function buildLegacyV4DataUrlDoc(formatVersion, dataUrl) {
  const doc = {
    meta: {
      id: 'doc0legv40',
      name: 'Legacy Data URLs v4',
      formatVersion,
      createdWith: 'archadev',
    },
    pages: [{ id: 'pg0legv401', name: 'Page 1', rootId: 'nd0v4page1' }],
    variables: [],
    comments: [],
    nodes: {
      nd0v4page1: {
        id: 'nd0v4page1',
        type: 'page',
        name: 'Page 1',
        parentId: null,
        children: ['nd0v4img01', 'nd0v4rct01'],
      },
      nd0v4img01: {
        id: 'nd0v4img01',
        type: 'image',
        name: 'Embedded Image Node',
        parentId: 'nd0v4page1',
        x: 40,
        y: 40,
        width: 128,
        height: 128,
        src: dataUrl,
        fit: 'fit',
        cornerRadius: 8,
      },
      nd0v4rct01: {
        id: 'nd0v4rct01',
        type: 'rect',
        name: 'Embedded Image Paint Box',
        parentId: 'nd0v4page1',
        x: 200,
        y: 40,
        width: 160,
        height: 128,
        cornerRadius: 8,
        fills: [
          {
            type: 'image',
            src: dataUrl,
            fit: 'tile',
            scale: 2,
            opacity: 1,
            visible: true,
          },
        ],
      },
    },
  };
  assertFixedIds(doc);
  return doc;
}

function buildMinimalEmptyDoc(formatVersion) {
  const doc = {
    meta: {
      id: 'doc0empty1',
      name: 'Untitled',
      formatVersion,
      createdWith: 'archadev',
    },
    pages: [{ id: 'pg0empty01', name: 'Page 1', rootId: 'nd0empage1' }],
    variables: [],
    comments: [],
    nodes: {
      nd0empage1: {
        id: 'nd0empage1',
        type: 'page',
        name: 'Page 1',
        parentId: null,
        children: [],
      },
    },
  };
  assertFixedIds(doc);
  return doc;
}

function rewriteZipEntries({ unzipSync, zipSync, strFromU8, strToU8 }, bytes, mutator) {
  const rawEntries = unzipSync(bytes);
  const jsonEntries = {};
  for (const [name, data] of Object.entries(rawEntries)) {
    jsonEntries[name] = JSON.parse(strFromU8(data));
  }
  mutator(jsonEntries);
  const packed = {};
  for (const [name, value] of Object.entries(jsonEntries)) {
    packed[name] = [strToU8(`${JSON.stringify(value, null, 2)}\n`), { level: 6, mtime: FIXED_MTIME }];
  }
  return zipSync(packed, { level: 6, mtime: FIXED_MTIME });
}

function parseAllNodes(doc, nodeSchema) {
  const parsedNodes = {};
  for (const [id, raw] of Object.entries(doc.nodes)) {
    parsedNodes[id] = nodeSchema.parse(raw);
  }
  return { ...doc, nodes: parsedNodes };
}

function writeFixture(name, bytes, decodeArcha) {
  const archaPath = path.join(OUT_DIR, `${name}.archa`);
  const expectedPath = path.join(OUT_DIR, `${name}.expected.json`);
  const decoded = decodeArcha(bytes);
  fs.writeFileSync(archaPath, bytes);
  fs.writeFileSync(expectedPath, `${JSON.stringify(decoded, null, 2)}\n`, 'utf8');
  return decoded;
}

async function main() {
  const mod = await loadOldArchaModule(OLD_REPO);
  const { encodeArcha, decodeArcha, FORMAT_VERSION, nodeSchema, newId, zipSync, unzipSync, strToU8, strFromU8 } = mod;

  if (typeof newId !== 'function' || !/^[0-9a-zA-Z]{10}$/.test(newId())) {
    throw new Error('Failed to verify newId from @archa/schema');
  }

  fs.mkdirSync(OUT_DIR, { recursive: true });
  const tinyPng = makeTinyPng(8, 8);
  const dataUrl = `data:image/png;base64,${tinyPng.toString('base64')}`;

  // 1. all-nodes (v5) + all-nodes-data/assets/images/hero.png
  const allNodesAssetPath = path.join(OUT_DIR, 'all-nodes-data/assets/images/hero.png');
  fs.mkdirSync(path.dirname(allNodesAssetPath), { recursive: true });
  fs.writeFileSync(allNodesAssetPath, tinyPng);

  const allNodesDoc = parseAllNodes(buildAllNodesDoc(FORMAT_VERSION), nodeSchema);
  const allNodesBytes = withFixedClock(() => encodeArcha(allNodesDoc));
  writeFixture('all-nodes', allNodesBytes, decodeArcha);

  // 2. deck (v5)
  const deckDoc = parseAllNodes(buildDeckDoc(FORMAT_VERSION), nodeSchema);
  const deckBytes = withFixedClock(() => encodeArcha(deckDoc));
  writeFixture('deck', deckBytes, decodeArcha);

  // 3. legacy-v1 (manifest formatVersion=1, document.json without variables/comments and meta.formatVersion=1)
  const v1BaseDoc = parseAllNodes(buildLegacyV1Doc(FORMAT_VERSION), nodeSchema);
  const v1BaseBytes = withFixedClock(() => encodeArcha(v1BaseDoc));
  const v1Bytes = rewriteZipEntries({ unzipSync, zipSync, strFromU8, strToU8 }, v1BaseBytes, (entries) => {
    entries['manifest.json'].formatVersion = 1;
    entries['document.json'].meta.formatVersion = 1;
    delete entries['document.json'].variables;
    delete entries['document.json'].comments;
  });
  writeFixture('legacy-v1', v1Bytes, decodeArcha);

  // 4. legacy-v4-dataurl (manifest formatVersion=4, data: URLs, no asset folder)
  const v4BaseDoc = parseAllNodes(buildLegacyV4DataUrlDoc(FORMAT_VERSION, dataUrl), nodeSchema);
  const v4BaseBytes = withFixedClock(() => encodeArcha(v4BaseDoc));
  const v4Bytes = rewriteZipEntries({ unzipSync, zipSync, strFromU8, strToU8 }, v4BaseBytes, (entries) => {
    entries['manifest.json'].formatVersion = 4;
    entries['document.json'].meta.formatVersion = 4;
  });
  writeFixture('legacy-v4-dataurl', v4Bytes, decodeArcha);

  // 5. minimal-empty (v5)
  const emptyDoc = parseAllNodes(buildMinimalEmptyDoc(FORMAT_VERSION), nodeSchema);
  const emptyBytes = withFixedClock(() => encodeArcha(emptyDoc));
  writeFixture('minimal-empty', emptyBytes, decodeArcha);

  console.log(`Generated 5 legacy fixtures into ${OUT_DIR}`);
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
