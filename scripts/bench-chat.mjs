#!/usr/bin/env node
/*
 * Chat-agent benchmark (plan CHAT_AGENT → Measure; plan REASONING_AGENT → Benchmarks).
 * Drives a running ArchaDev (dev or installed) over its core socket and runs three prompts in one
 * new document: a full page, a new section, a small edit. Records per prompt: time to first visible
 * output, total time, tool calls, revision loops; saves a PNG of the page frame after each prompt.
 *
 *   ARCHA_HOME=<the app's home> node scripts/bench-chat.mjs --out <dir> [--agent claude] [--model sonnet] [--label before] [--warm]
 *
 * Real agent runs: they cost the signed-in account's usage. Never point ARCHA_HOME at a real home you care about.
 */
import { mkdirSync, readFileSync, writeFileSync, copyFileSync, existsSync } from 'node:fs';
import { connect } from 'node:net';
import { homedir } from 'node:os';
import { join } from 'node:path';

const arg = (name, fallback) => { const i = process.argv.indexOf(`--${name}`); return i > 0 ? process.argv[i + 1] : fallback; };
const out = arg('out', 'bench-out');
const agent = arg('agent', 'claude');
const model = arg('model', 'sonnet');
const label = arg('label', 'run');
const only = arg('only', '');
/** --warm: start the thread's agent process first, like the app does when the composer gets focus. */
const warm = process.argv.includes('--warm');
mkdirSync(out, { recursive: true });

export const PROMPTS = [
  { id: 'page', size: 'page', text: 'Design a landing page for a coffee shop.' },
  { id: 'section', size: 'section', text: 'Add a pricing section with 3 tiers to the landing page.' },
  { id: 'edit', size: 'edit', text: 'Make the hero button bigger and change its color.' },
];

const home = process.env.ARCHA_HOME || join(homedir(), '.archadev');
const info = JSON.parse(readFileSync(join(home, 'runtime', 'core.json'), 'utf8'));

/* ------------------------------ tiny RPC client ----------------------------- */
const socket = connect(info.socket);
socket.setEncoding('utf8');
let buf = '';
let nextId = 1;
const pending = new Map();
const handlers = new Map();
socket.on('data', (chunk) => {
  buf += chunk;
  let i;
  while ((i = buf.indexOf('\n')) >= 0) {
    const line = buf.slice(0, i); buf = buf.slice(i + 1);
    if (!line.trim()) continue;
    const m = JSON.parse(line);
    if (m.t === 'res') { const p = pending.get(m.id); pending.delete(m.id); if (p) (m.ok ? p.resolve(m.result) : p.reject(new Error(m.error.message))); }
    else if (m.t === 'evt') for (const h of handlers.get(m.event) ?? []) h(m.data);
  }
});
const send = (o) => socket.write(`${JSON.stringify(o)}\n`);
const call = (method, params) => new Promise((resolve, reject) => { const id = nextId++; pending.set(id, { resolve, reject }); send({ t: 'req', id, method, params }); });
const on = (event, cb) => { const s = handlers.get(event) ?? new Set(); s.add(cb); handlers.set(event, s); };
await new Promise((r) => socket.once('connect', r));
send({ t: 'hello', client: { kind: 'cli', name: 'bench' }, token: info.token });

/* --------------------------------- one turn -------------------------------- */
function runTurn(docId, prompt, warmThread) {
  return new Promise((resolve, reject) => {
    const t0 = Date.now();
    const m = { firstOutputMs: null, firstThinkingMs: null, totalMs: null, toolCalls: 0, executeCalls: 0, revisionLoops: 0, thinkingBlocks: 0, plan: false, status: '', reply: '', tools: [] };
    let runId = null;
    let threadId = warmThread ?? null;
    let checked = false; // a check (screenshot / compare / issues in a reply) happened since the last build call
    const first = () => { if (m.firstOutputMs === null) m.firstOutputMs = Date.now() - t0; };
    const mine = (e) => e.docId === docId && (!threadId || e.threadId === threadId) && (!runId || !e.runId || e.runId === runId);
    on('chat.delta', (e) => { if (mine(e) && e.text) first(); });
    on('chat.thinking', (e) => { if (mine(e)) { first(); if (m.firstThinkingMs === null) m.firstThinkingMs = Date.now() - t0; } });
    on('chat.message', (e) => {
      if (!mine(e) || e.role === 'user') return;
      if (e.role === 'thinking') { m.thinkingBlocks++; first(); if (m.firstThinkingMs === null) m.firstThinkingMs = Date.now() - t0; return; }
      if (e.role === 'agent') { first(); m.reply = e.text; return; }
      if (e.role !== 'tool') return;
      // Result updates re-send the same message id: count each call once.
      if (m.tools.some((t) => t.id === e.id)) {
        const t = m.tools.find((x) => x.id === e.id);
        if (e.result !== undefined && t.result === undefined) {
          t.result = e.result;
          if (/Issues detected/.test(e.result)) checked = true;
          // Like the core's guard: only a build call that went through counts as a fix round.
          if (t.revision && !/^FAILED/.test(e.result)) m.revisionLoops++;
        }
        return;
      }
      first();
      const name = e.text.split(' · ')[0].trim();
      m.tools.push({ id: e.id, name, text: e.text, phase: e.phase, why: e.why, at: Date.now() - t0 });
      m.toolCalls++;
      if (name === 'plan') m.plan = true;
      // Same rule as the core's RevisionGuard: a build call after a check, or one the agent tagged "check".
      if (name === 'screenshot' || name === 'compare') checked = true;
      else if (name === 'execute' || name === 'place_svg') {
        m.executeCalls++;
        m.tools.at(-1).revision = (checked || e.phase === 'check') && m.executeCalls > 1;
        checked = false;
      }
    });
    on('chat.run', (e) => {
      if (!runId || e.runId !== runId || e.status === 'running') return;
      m.totalMs = Date.now() - t0;
      m.status = e.status;
      resolve(m);
    });
    call('chat.send', { docId, agent, prompt, model, ...(warmThread ? { threadId: warmThread } : {}) }).then((r) => { runId = r.runId; threadId = r.threadId; }, reject);
    setTimeout(() => reject(new Error(`timeout: ${prompt}`)), 20 * 60_000);
  });
}

/* ---------------------------------- main ----------------------------------- */
const { docId } = await call('doc.new', { name: `bench-${label}` });
const results = [];
for (const p of PROMPTS) {
  if (only && !only.split(',').includes(p.id)) continue;
  process.stdout.write(`${label} · ${p.id} … `);
  let warmThread;
  if (warm) {
    warmThread = (await call('chat.warm', { docId, agent, model })).threadId;
    await new Promise((r) => setTimeout(r, 8000)); // CLI + MCP server start-up, as while the person types
  }
  const r = await runTurn(docId, p.text, warmThread);
  // The page frame: the largest top-level frame.
  const state = await call('agent.state', { docId });
  const ids = [...String(state).matchAll(/"([A-Za-z0-9_-]{6,40})"[^\n]*?(\d+)\s*[×x]\s*(\d+)/g)].map((x) => ({ id: x[1], area: Number(x[2]) * Number(x[3]) })).sort((a, b) => b.area - a.area);
  if (ids[0]) {
    try {
      const shot = await call('agent.screenshot', { docId, node: ids[0].id, scale: 1 });
      const file = join(out, `${label}-${p.id}.png`);
      if (shot.png) writeFileSync(file, Buffer.from(shot.png, 'base64'));
      else if (shot.path && existsSync(shot.path)) copyFileSync(shot.path, file);
      r.screenshot = file;
    } catch (e) { r.screenshot = `failed: ${e.message}`; }
  }
  results.push({ prompt: p.id, size: p.size, ...r, tools: r.tools.map(({ name, phase, why, at, revision }) => ({ name, phase, why, at, revision })) });
  console.log(`${r.status} · first ${r.firstOutputMs} ms · total ${r.totalMs} ms · ${r.toolCalls} tools · ${r.revisionLoops} revisions`);
}
writeFileSync(join(out, `${label}.json`), JSON.stringify({ label, agent, model, warm, at: new Date().toISOString(), docId, results }, null, 2));
socket.end();
process.exit(0);
