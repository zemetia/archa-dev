import { describe, expect, it } from 'vitest';
import type { ChatMessage } from '../src/index';
import { classifyTask, groupTurn, phaseOf, planState, referenceUrls, RevisionGuard, TASK_PROFILES, turnBrief, wantsResearch } from '../src/reasoning';
import { guidesFor, guideText, skillCoveredBy } from '../src/design-guides';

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
  it('scales effort, phases and revisions with size', () => {
    expect(TASK_PROFILES.edit).toMatchObject({ effort: 'low', revisions: 0 });
    expect(TASK_PROFILES.edit.phases).not.toContain('plan');
    expect(TASK_PROFILES.edit.phases).not.toContain('check');
    expect(TASK_PROFILES.section).toMatchObject({ effort: 'medium', revisions: 1 });
    expect(TASK_PROFILES.page).toMatchObject({ effort: 'medium', revisions: 1 });
    // Page effort stays at medium (not higher than section) to avoid extra latency.
    expect(TASK_PROFILES.page.effort).toBe(TASK_PROFILES.section.effort);

    expect(turnBrief(TASK_PROFILES.edit)).toMatch(/no set_plan/i);
    expect(turnBrief(TASK_PROFILES.edit)).toMatch(/skip check entirely/i);
    expect(turnBrief(TASK_PROFILES.edit)).toMatch(/at most 1 inspect call/i);
    expect(turnBrief(TASK_PROFILES.edit)).toMatch(/no external tools/i);
    expect(turnBrief(TASK_PROFILES.section)).toMatch(/same turn\/message as your first execute/i);
    expect(turnBrief(TASK_PROFILES.section)).toMatch(/unless there is a concrete layout fault/i);
    expect(turnBrief(TASK_PROFILES.page)).toMatch(/same turn\/message as your first execute/i);
    expect(turnBrief(TASK_PROFILES.page)).toMatch(/multiple sections per execute/i);
    expect(turnBrief(TASK_PROFILES.page)).toMatch(/at most 1 revision call/i);
    expect(turnBrief(TASK_PROFILES.page, { research: false })).toMatch(/at most 1 inspect call/i);
    expect(turnBrief(TASK_PROFILES.page, { research: false })).toMatch(/no web research/i);
    expect(turnBrief(TASK_PROFILES.page, { research: false })).toMatch(/in the build call itself with image\(/i);
    expect(turnBrief(TASK_PROFILES.edit)).toMatch(/^Task size: small edit .*Open with one short visible line/);
    expect(turnBrief(TASK_PROFILES.page)).toMatch(/Open with one short visible line \(what you will build\) before any tool call/);
    expect(turnBrief(TASK_PROFILES.page, { research: false })).toMatch(/place_image \/ image\(\)/i);
    expect(turnBrief(TASK_PROFILES.page, { research: true })).toMatch(/capture \{ url \} every web page the person named BEFORE Plan\+Build/i);
    expect(turnBrief(TASK_PROFILES.page, { research: true })).toMatch(/compare\(node/i);
  });

  it('referenceUrls keeps every page a conversation named, first mention first', () => {
    expect(referenceUrls(['tiru https://axen.software/en ya', 'buat lebih mirip', 'juga lihat www.stripe.com.'])).toEqual(['https://axen.software/en', 'https://www.stripe.com']);
    expect(referenceUrls(['no links here'])).toEqual([]);
  });
});

describe('wantsResearch', () => {
  it('stays off for ordinary design requests and local asset filenames', () => {
    expect(wantsResearch('Design a landing page for a coffee shop.')).toBe(false);
    expect(wantsResearch('Add a pricing section with 3 tiers to the landing page.')).toBe(false);
    expect(wantsResearch('Make the hero button bigger and change its color.')).toBe(false);
    expect(wantsResearch('Design a clean SaaS dashboard like a pro')).toBe(false);
    expect(wantsResearch('Rebuild hero.png and save to landing.archa')).toBe(false);
  });

  it('detects explicit research, URLs, and site references', () => {
    expect(wantsResearch('Research coffee shop websites and design a landing page.')).toBe(true);
    expect(wantsResearch('Look at https://stripe.com and build a pricing page.')).toBe(true);
    expect(wantsResearch('Design a homepage like linear.app')).toBe(true);
    expect(wantsResearch('Check localhost:3000 and match the header')).toBe(true);
    expect(wantsResearch('Visit vercel.com for inspiration')).toBe(true);
    expect(wantsResearch('Cari referensi landing page kompetitor')).toBe(true);
  });
});

describe('RevisionGuard', () => {
  it('enforces a 0-revision cap for small edits while allowing reads', () => {
    const g = new RevisionGuard(TASK_PROFILES.edit.revisions);
    expect(g.call('inspect')).toBeUndefined();
    expect(g.call('execute')).toBeUndefined(); // the edit itself
    expect(g.call('screenshot')).toBeUndefined();
    expect(g.call('execute')).toMatch(/Revision cap reached \(0 fix calls/);
    expect(g.loops).toBe(1);
  });
  it('counts a build after a check as one revision loop and warns past the cap of 1', () => {
    const g = new RevisionGuard(TASK_PROFILES.page.revisions);
    expect(g.call('execute')).toBeUndefined(); // first build batch
    expect(g.call('execute')).toBeUndefined(); // second build batch, no check in between
    expect(g.call('screenshot')).toBeUndefined();
    expect(g.call('execute')).toBeUndefined(); // revision 1 = within the cap
    expect(g.loops).toBe(1);
    g.call('screenshot');
    expect(g.call('execute')).toMatch(/Revision cap reached \(1 fix call /);
    expect(g.loops).toBe(2);
  });
  it('treats a build the agent tagged "check" as a fix round', () => {
    const g = new RevisionGuard(1);
    g.call('execute');
    expect(g.call('execute', 'check')).toBeUndefined();
    expect(g.loops).toBe(1);
    expect(g.call('place_svg', 'check')).toMatch(/1 fix call /);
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

describe('skills covered by guides', () => {
  it('leaves design-website out when the landing guide rides along, keeps it otherwise', () => {
    const topics = guidesFor('Design a landing page for a coffee shop.');
    expect(topics).toContain('landing');
    expect(skillCoveredBy('design-website', topics)).toBe(true);
    expect(skillCoveredBy('design-website', guidesFor('Draw a logo mark'))).toBe(false);
    expect(skillCoveredBy('brand-voice', topics)).toBe(false);
    // The guide carries the skill's canvas rules instead.
    expect(guideText('landing')).toMatch(/No eyebrows/);
    expect(guideText('landing')).toMatch(/Three planes/);
  });
});

describe('opening line', () => {
  it('asks agents that think silently for a lone say call first', () => {
    expect(turnBrief(TASK_PROFILES.page, { opener: 'say' })).toMatch(/FIRST action.*call say \{ text \} alone/);
    expect(turnBrief(TASK_PROFILES.page, { opener: 'say' })).not.toMatch(/Open with one short visible line/);
  });
});
