// Headless driver for the canvas bench (Windows Chrome by default). Needs `pnpm bench` running on :1421.
// usage: node bench/run-headless.mjs [cpuThrottleRate=1]   (CHROME env overrides the browser path)
// Headless Chrome is software-rendered and not vsync-capped, so numbers are relative, not what a GPU build shows.
import { spawn } from 'node:child_process';
import { mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const rate = Number(process.argv[2] ?? 1);
const chromePath = process.env.CHROME ?? 'C:/Program Files/Google/Chrome/Application/chrome.exe';
const chrome = spawn(chromePath, ['--headless=new', '--remote-debugging-port=9333', `--user-data-dir=${mkdtempSync(join(tmpdir(), 'archa-bench-'))}`, '--window-size=1500,900', '--disable-background-timer-throttling', '--disable-renderer-backgrounding', 'about:blank'], { stdio: 'ignore' });
await new Promise((r) => setTimeout(r, 3000));
const tabs = await (await fetch('http://127.0.0.1:9333/json')).json();
const ws = new WebSocket(tabs.find((t) => t.type === 'page').webSocketDebuggerUrl);
await new Promise((r) => (ws.onopen = r));
let id = 0;
const pend = new Map();
ws.onmessage = (e) => { const m = JSON.parse(e.data); if (m.id && pend.has(m.id)) { pend.get(m.id)(m); pend.delete(m.id); } };
const send = (method, params = {}) => new Promise((r) => { const i = ++id; pend.set(i, r); ws.send(JSON.stringify({ id: i, method, params })); });
await send('Runtime.enable');
if (rate > 1) await send('Emulation.setCPUThrottlingRate', { rate });
await send('Page.navigate', { url: 'http://localhost:1421/bench/index.html?auto=1' });
let res = null;
for (let i = 0; i < 400 && !res; i++) {
  await new Promise((r) => setTimeout(r, 1000));
  const r = await send('Runtime.evaluate', { expression: 'JSON.stringify(window.__benchResult||null)', returnByValue: true });
  res = JSON.parse(r.result?.result?.value ?? 'null');
}
chrome.kill();
if (!res) { console.error('bench timed out'); process.exit(1); }
const cols = ['scenario', 'frameP95Ms', 'redraws', 'redrawGapP95Ms', 'redrawGapMaxMs', 'handlerTotalMs', 'revBumpsDuringDragAndDrop', 'revSubscriberRenders', 'canvasCommits', 'cacheHits', 'cacheMisses', 'cacheEvictions', 'runLayoutCalls', 'runLayoutIncremental', 'runLayoutMs', 'runLayoutNodesVisited'];
console.log(cols.join(' | '));
for (const r of res) console.log(cols.map((c) => r[c]).join(' | '));
console.log(JSON.stringify(res));
process.exit(0);
