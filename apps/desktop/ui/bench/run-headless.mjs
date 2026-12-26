// Headless driver for the canvas bench (Windows Chrome by default). Needs `pnpm bench` running on :1421.
// usage: node bench/run-headless.mjs [cpuThrottleRate=1] [query=''] [dpr=1] [outfile]   e.g. 'suite=view' | 'suite=over&slides=40' 2   (CHROME env overrides the browser path)
// Headless Chrome is software-rendered and not vsync-capped, so numbers are relative, not what a GPU build shows.
import { spawn, spawnSync } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const rate = Number(process.argv[2] ?? 1);
const query = process.argv[3] ?? '';
const dpr = Number(process.argv[4] ?? 1);
const outFile = process.argv[5];
const chromePath = process.env.CHROME ?? 'C:/Program Files/Google/Chrome/Application/chrome.exe';
// Profile dir is removed on exit (each one is hundreds of MB); BENCH_TMP moves it off a small system drive.
const profileDir = mkdtempSync(join(process.env.BENCH_TMP ?? tmpdir(), 'archa-bench-'));
const cleanup = () => { try { rmSync(profileDir, { recursive: true, force: true }); } catch { /* chrome may still hold files */ } };
process.on('exit', cleanup);
const chrome = spawn(
  chromePath,
  [
    '--headless=new',
    '--remote-debugging-port=9333',
    `--user-data-dir=${profileDir}`,
    '--window-size=1500,900',
    '--disable-background-timer-throttling',
    '--disable-renderer-backgrounding',
    'about:blank',
  ],
  { stdio: 'ignore' },
);
await new Promise((r) => setTimeout(r, 3000));
const tabs = await (await fetch('http://127.0.0.1:9333/json')).json();
const ws = new WebSocket(tabs.find((t) => t.type === 'page').webSocketDebuggerUrl);
await new Promise((r) => (ws.onopen = r));
let id = 0;
const pend = new Map();
ws.onmessage = (e) => {
  const m = JSON.parse(e.data);
  if (m.id && pend.has(m.id)) {
    pend.get(m.id)(m);
    pend.delete(m.id);
  }
};
const send = (method, params = {}) =>
  new Promise((r) => {
    const i = ++id;
    pend.set(i, r);
    ws.send(JSON.stringify({ id: i, method, params }));
  });
await send('Runtime.enable');
if (dpr !== 1)
  await send('Emulation.setDeviceMetricsOverride', {
    width: 1500,
    height: 900,
    deviceScaleFactor: dpr,
    mobile: false,
  });
if (rate > 1) await send('Emulation.setCPUThrottlingRate', { rate });
if (process.env.PROFILE) { await send('Profiler.enable'); await send('Profiler.setSamplingInterval', { interval: 200 }); }
await send('Page.navigate', { url: `http://localhost:1421/bench/index.html?auto=1&${query}` });
let res = null;
let profiling = false;
for (let i = 0; i < 400 && !res; i++) {
  for (let w = 0; w < 20; w++) {
    await new Promise((r) => setTimeout(r, 50));
    if (process.env.PROFILE && !profiling) {
      const ph = await send('Runtime.evaluate', { expression: 'window.__phase || null', returnByValue: true });
      if (String(ph.result?.result?.value ?? '').includes(process.env.PROFILE_PHASE ?? 'toggle')) { profiling = true; await send('Profiler.start'); }
    }
  }
  const r = await send('Runtime.evaluate', {
    expression: 'JSON.stringify(window.__benchResult||null)',
    returnByValue: true,
  });
  res = JSON.parse(r.result?.result?.value ?? 'null');
}
if (process.env.PROFILE) {
  const { result: { profile } } = await send('Profiler.stop');
  const self = new Map();
  const byId = new Map(profile.nodes.map((n) => [n.id, n]));
  profile.samples.forEach((id, i) => { const n = byId.get(id); const k = `${n.callFrame.functionName || '(anon)'} ${n.callFrame.url.split('/').slice(-2).join('/')}:${n.callFrame.lineNumber}`; self.set(k, (self.get(k) ?? 0) + (profile.timeDeltas[i] ?? 0) / 1000); });
  console.log('TOP SELF ms'); for (const [k, v] of [...self].sort((a, b) => b[1] - a[1]).slice(0, 25)) console.log(v.toFixed(0).padStart(6), k);
}
if (process.platform === 'win32') spawnSync('taskkill', ['/PID', String(chrome.pid), '/T', '/F']); else chrome.kill();
if (!res) {
  console.error('bench timed out');
  process.exit(1);
}
const cols = [
  'scenario',
  'frameP95Ms',
  'redraws',
  'frameP50Ms',
  'redrawGapP95Ms',
  'redrawGapMaxMs',
  'handlerTotalMs',
  'revBumpsDuringDragAndDrop',
  'revSubscriberRenders',
  'canvasCommits',
  'cacheHits',
  'cacheMisses',
  'cacheEvictions',
  'cacheMb',
  'panelRenderMs', 'longTaskMs', 'thumbEncodes',
  'panelCommits',
  'runLayoutCalls',
  'runLayoutIncremental',
  'runLayoutMs',
  'runLayoutNodesVisited',
];
console.log(cols.join(' | '));
for (const r of res) console.log(cols.map((c) => r[c]).join(' | '));
console.log(JSON.stringify(res));
if (outFile) (await import('node:fs')).writeFileSync(outFile, JSON.stringify(res));
process.exit(0);
