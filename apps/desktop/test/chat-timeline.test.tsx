import { describe, expect, it } from 'vitest';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import type { ChatMessage } from '@archa/protocol';
import { LiveThinking, ThinkingRow, Turn, turnsOf, type TimelineItem } from '../src/renderer/ui/ChatTimeline';

/* The chat timeline (blueprint AGENT_BRIDGE/08): thinking rows, phase groups, plan card. */

let n = 0;
const item = (role: ChatMessage['role'], text: string, extra: Partial<ChatMessage> = {}): TimelineItem =>
  ({ id: `m${++n}`, docId: 'd', runId: 'r1', threadId: 't', role, agent: 'claude', text, ts: n, nodeIds: [], ...extra });
const html = (el: Parameters<typeof renderToStaticMarkup>[0]) => renderToStaticMarkup(el).replace(/<!-- -->/g, '');

describe('thinking rows', () => {
  it('a finished block folds to one line with its duration', () => {
    const out = html(createElement(ThinkingRow, { text: 'Grid first.', ms: 6200 }));
    expect(out).toContain('Thought for 6s');
    expect(out).not.toContain('Grid first.'); // collapsed until opened
  });
  it('a block without shared text is not expandable', () => {
    expect(html(createElement(ThinkingRow, { text: '', ms: 3000 }))).toContain('disabled');
  });
  it('a live block streams under "Thinking…"', () => {
    const out = html(createElement(LiveThinking, { text: 'Checking contrast of the CTA', startedAt: Date.now() - 2000 }));
    expect(out).toContain('Thinking…');
    expect(out).toContain('Checking contrast of the CTA');
  });
});

describe('turn timeline', () => {
  const turn = [
    item('thinking', 'What is there?', { elapsedMs: 2000 }),
    item('tool', 'inspect · whole page', { callId: 'a', result: 'ok', durationMs: 300 }),
    item('tool', 'plan · 3 steps', { callId: 'b', result: 'ok', plan: ['Structure', 'Hero', 'Menu'] }),
    item('tool', 'execute · hero · 20 lines', { callId: 'c', result: 'OK', why: 'Hero sets the type scale', step: 2, durationMs: 4100 }),
    item('agent', 'Made a landing page.'),
  ];
  const render = (m: TimelineItem) => createElement('p', null, m.text);

  it('groups steps under phases, shows each why, and ticks the plan', () => {
    const out = html(createElement(Turn, { items: turn, running: true, showThinking: true, render }));
    const header = (p: string) => out.indexOf(`text-fg-muted">${p}</span>`);
    expect(header('Understand')).toBeGreaterThan(0);
    expect(header('Understand')).toBeLessThan(header('Plan'));
    expect(header('Plan')).toBeLessThan(header('Build'));
    expect(out).toContain('Build');
    expect(out).toContain('Hero sets the type scale');
    expect(out).toContain('4.1s');
    expect(out).toContain('1/3'); // step 2 in progress → step 1 done
    expect(out).toContain('<p>Made a landing page.</p>');
  });

  it('hides thinking rows when the setting is off', () => {
    expect(html(createElement(Turn, { items: turn, running: false, showThinking: false, render }))).not.toContain('Thought for');
    expect(html(createElement(Turn, { items: turn, running: false, showThinking: true, render }))).toContain('Thought for 2s');
  });

  it('splits a thread into turns by run', () => {
    const t = turnsOf([item('user', 'hi', { runId: 'r1' }), ...turn, item('user', 'again', { runId: 'r2' }), item('agent', 'ok', { runId: 'r2' })]);
    expect(t.map((x) => x.items.length)).toEqual([1, 5, 1, 1]);
  });
});
