import { describe, expect, it } from 'vitest';
import type { ChatMessage } from '../src/index';
import { classifyTask, groupTurn, phaseOf, planState, RevisionGuard, TASK_PROFILES, turnBrief } from '../src/reasoning';

let n = 0;
const msg = (role: ChatMessage['role'], text: string, extra: Partial<ChatMessage> = {}): ChatMessage =>
  ({ id: `m${++n}`, docId: 'd', runId: 'r', threadId: 't', role, agent: 'claude', text, ts: n, ...extra });

describe('classifyTask', () => {
  it('sizes the three benchmark prompts', () => {
    expect(classifyTask('Design a landing page for a coffee shop.', { topLevel: 0 })).toBe('page');
    expect(classifyTask('Add a pricing section with 3 tiers to the landing page.', { topLevel: 1 })).toBe('section');
    expect(classifyTask('Make the hero button bigger and change its color.', { topLevel: 1 })).toBe('edit');
  });
  it('never treats a request on an empty canvas as a small edit', () => {
    expect(classifyTask('Make it blue', { topLevel: 0 })).toBe('page');
    expect(classifyTask('A pricing card', { topLevel: 0 })).toBe('section');
  });
  it('reads Indonesian requests', () => {
    expect(classifyTask('Ubah warna tombol jadi hijau', { topLevel: 2 })).toBe('edit');
    expect(classifyTask('Tambahkan bagian testimoni', { topLevel: 2 })).toBe('section');
  });
  it('scales effort and revisions with size', () => {
    expect(TASK_PROFILES.edit.effort).toBe('low');
    expect(TASK_PROFILES.edit.phases).not.toContain('plan');
    expect(TASK_PROFILES.page.revisions).toBe(2);
    expect(turnBrief(TASK_PROFILES.edit)).toMatch(/no plan tool/i);
    expect(turnBrief(TASK_PROFILES.page)).toMatch(/at most 2 fix calls/);
  });
});

describe('RevisionGuard', () => {
  it('counts a build after a check as one revision loop and warns past the cap', () => {
    const g = new RevisionGuard(1);
    expect(g.call('execute')).toBeUndefined(); // first build
    expect(g.call('execute')).toBeUndefined(); // more building, no check in between
    expect(g.call('screenshot')).toBeUndefined();
    expect(g.call('execute')).toBeUndefined(); // revision 1 = within the cap
    expect(g.loops).toBe(1);
    g.call('screenshot');
    expect(g.call('execute')).toMatch(/Revision cap reached/);
    expect(g.loops).toBe(2);
  });
  it('treats a build the agent tagged "check" as a fix round', () => {
    const g = new RevisionGuard(2);
    g.call('execute');
    g.call('execute', 'check');
    g.call('execute', 'check');
    expect(g.loops).toBe(2);
    expect(g.call('place_svg', 'check')).toMatch(/2 fix calls/);
  });
  it('ignores reads', () => {
    const g = new RevisionGuard(0);
    expect(g.call('inspect')).toBeUndefined();
    expect(g.call('get_state')).toBeUndefined();
    expect(g.loops).toBe(0);
  });
});

describe('groupTurn', () => {
  it('groups steps under their phase and keeps replies apart', () => {
    const blocks = groupTurn([
      msg('thinking', 'What is on the canvas?'),
      msg('tool', 'inspect · whole page'),
      msg('tool', 'plan · 4 steps', { plan: ['a', 'b', 'c', 'd'] }),
      msg('tool', 'execute · hero · 20 lines', { why: 'Hero first' }),
      msg('tool', 'execute · menu · 30 lines'),
      msg('tool', 'screenshot · Page'),
      msg('tool', 'execute · fix spacing · 3 lines', { phase: 'check' }),
      msg('agent', 'Done.'),
    ]);
    expect(blocks.map((b) => (b.kind === 'phase' ? `${b.phase}:${b.items.length}` : 'reply'))).toEqual(['understand:2', 'plan:1', 'build:2', 'check:2', 'reply']);
  });
  it('gives thinking the phase of the step it leads into, else the last phase', () => {
    const blocks = groupTurn([msg('tool', 'execute · a'), msg('thinking', 'hm'), msg('tool', 'screenshot · x'), msg('thinking', 'all good')]);
    expect(blocks.map((b) => (b.kind === 'phase' ? `${b.phase}:${b.items.map((i) => i.role).join(',')}` : 'm'))).toEqual(['build:tool', 'check:thinking,tool,thinking']);
  });
  it('maps tools to phases unless the agent said otherwise', () => {
    expect(phaseOf('get_state')).toBe('understand');
    expect(phaseOf('screenshot')).toBe('check');
    expect(phaseOf('execute', 'check')).toBe('check');
    expect(phaseOf('execute', 'nonsense')).toBe('build');
  });
});

describe('planState', () => {
  const plan = msg('tool', 'plan', { plan: ['Structure', 'Hero', 'Menu', 'Footer'] });
  it('ticks steps before the one being worked on', () => {
    const s = planState([plan, msg('tool', 'execute', { step: 1 }), msg('tool', 'execute', { step: 3 })], false);
    expect(s).toEqual({ items: plan.plan, done: 2, current: 2 });
  });
  it('ticks everything when the turn finished', () => {
    expect(planState([plan, msg('tool', 'execute', { step: 2 })], true)?.done).toBe(4);
  });
  it('is null without a plan call', () => {
    expect(planState([msg('tool', 'execute')], false)).toBeNull();
  });
});
