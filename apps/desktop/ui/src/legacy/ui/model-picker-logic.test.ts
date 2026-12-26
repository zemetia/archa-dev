import type { AgentModel, ModelCatalog } from '@archa/protocol';
import { describe, expect, it, vi } from 'vitest';
import {
  createPickerActions, dotCenters, fillShare, levelAtFraction, levelAtPointer, sliderKey,
  ageLabel, droppedModelNotice, effectiveEffort, freshnessLine, listKey, refreshTitle, groupModels, keys, loadPrefs, savePick, searchModels, selectable, triggerLabel, type KV, type PickerEntry,
} from './model-picker-logic';

const m = (id: string, label: string, over: Partial<AgentModel> = {}): AgentModel => ({
  id, label, agent: 'claude', group: 'main', needsUpdate: false, effortLevels: ['low', 'medium', 'high'], defaultEffort: 'medium', fastMode: false, ...over,
});
const e = (model: AgentModel, agent = 'claude', agentLabel = 'Claude Code'): PickerEntry => ({ agent, agentLabel, model });

const entries = [
  e(m('claude-opus-5-5', 'Opus 5.5', { fastMode: true })),
  e(m('claude-sonnet-5-5', 'Sonnet 5.5')),
  e(m('claude-sonnet-4-6', 'Sonnet 4.6', { group: 'more' })),
  e(m('claude-fable-5-2', 'Fable 5.2', { needsUpdate: true, minCliVersion: '2.1.354' })),
  e(m('claude-x', 'X', { needsUpdate: true, minCliVersion: '2.1.290' })),
  e(m('gemini-helium', 'Gemini Helium', { agent: 'agy' }), 'agy', 'Antigravity'),
];

describe('searchModels', () => {
  it('keeps everything for an empty query', () => {
    expect(searchModels(entries, '  ')).toHaveLength(entries.length);
  });
  it('matches label, id and agent name, all words, ignoring case and separators', () => {
    expect(searchModels(entries, 'sonnet').map((x) => x.model.id)).toEqual(['claude-sonnet-5-5', 'claude-sonnet-4-6']);
    expect(searchModels(entries, 'SONNET 4').map((x) => x.model.id)).toEqual(['claude-sonnet-4-6']);
    expect(searchModels(entries, 'claude-opus').map((x) => x.model.id)).toEqual(['claude-opus-5-5']);
    expect(searchModels(entries, 'antigravity').map((x) => x.model.id)).toEqual(['gemini-helium']);
    expect(searchModels(entries, 'nothing here')).toEqual([]);
  });
});

describe('groupModels', () => {
  const sections = groupModels(entries.filter((x) => x.agent === 'claude'));
  it('lists recommended, then more, then one dim section per required version, newest first', () => {
    expect(sections.map((s) => s.title)).toEqual(['Recommended', 'More models', 'Requires Claude Code 2.1.354+', 'Requires Claude Code 2.1.290+']);
    expect(sections.map((s) => s.requiresUpdate)).toEqual([false, false, true, true]);
    expect(sections[0]?.items.map((x) => x.model.id)).toEqual(['claude-opus-5-5', 'claude-sonnet-5-5']);
  });
  it('has no heading when there is a single usable group', () => {
    expect(groupModels([e(m('a', 'A'))])[0]?.title).toBeNull();
  });
  it('never offers models that need an update to the keyboard', () => {
    expect(selectable(sections).map((x) => x.model.id)).toEqual(['claude-opus-5-5', 'claude-sonnet-5-5', 'claude-sonnet-4-6']);
  });
});

describe('effectiveEffort', () => {
  const model = m('a', 'A', { effortLevels: ['low', 'high'], defaultEffort: 'high' });
  it('uses the remembered level when still offered, else the default, else the first', () => {
    expect(effectiveEffort(model, 'low')).toBe('low');
    expect(effectiveEffort(model, 'max')).toBe('high');
    expect(effectiveEffort(m('b', 'B', { effortLevels: ['low', 'high'] }), null)).toBe('low');
  });
  it('is empty for a model without effort levels', () => {
    expect(effectiveEffort(m('c', 'C', { effortLevels: [] }), 'high')).toBe('');
    expect(effectiveEffort(undefined, 'high')).toBe('');
  });
});

describe('triggerLabel', () => {
  it('shows model and effort, plus Fast only when the model supports it', () => {
    const opus = m('o', 'Opus 5.5', { fastMode: true });
    expect(triggerLabel(m('s', 'Sonnet 5.5'), 'medium', false, 's')).toBe('Sonnet 5.5 Med');
    expect(triggerLabel(opus, 'xhigh', true, 'o')).toBe('Opus 5.5 Extra Fast');
    expect(triggerLabel(m('s', 'S'), 'low', true, 's')).toBe('S Low');
    expect(triggerLabel(undefined, '', false, '')).toBe('Default');
    expect(triggerLabel(undefined, '', false, 'saved-id')).toBe('saved-id');
  });
});

describe('remembered choices', () => {
  const memory = (): KV & { data: Map<string, string> } => {
    const data = new Map<string, string>();
    return { data, get: (k) => data.get(k) ?? null, set: (k, v) => void data.set(k, v) };
  };
  it('stores the agent, the model per agent, and effort/fast per model', () => {
    const kv = memory();
    savePick(kv, { agent: 'claude', model: 'claude-opus-5-5', effort: 'high', fast: true });
    savePick(kv, { agent: 'agy', model: 'gemini-helium', effort: 'low', fast: false });
    expect(kv.get(keys.agent)).toBe('agy');
    expect(kv.get(keys.model('claude'))).toBe('claude-opus-5-5');
    expect(loadPrefs(kv, 'claude', 'claude-opus-5-5')).toEqual({ effort: 'high', fast: true });
    expect(loadPrefs(kv, 'agy', 'gemini-helium')).toEqual({ effort: 'low', fast: false });
    expect(loadPrefs(kv, 'claude', 'claude-sonnet-5-5')).toEqual({ effort: null, fast: false });
  });
  it('does not store effort for the default model', () => {
    const kv = memory();
    savePick(kv, { agent: 'claude', model: '', effort: '', fast: false });
    expect([...kv.data.keys()]).toEqual([keys.agent, keys.model('claude')]);
  });
});

describe('freshness', () => {
  const DAY = 86_400_000;
  const now = 100 * DAY;
  const cat = (over: Partial<ModelCatalog>): ModelCatalog => ({ agent: 'claude', installed: true, source: 'cli', models: [], ...over });
  it('words the age', () => {
    expect(ageLabel(now - 1000, now)).toBe('just now');
    expect(ageLabel(now - 5 * 3_600_000, now)).toBe('5 hours ago');
    expect(ageLabel(now - 24 * DAY, now)).toBe('24 days ago');
    expect(ageLabel(now - DAY, now)).toBe('1 day ago');
  });
  it('shows how old the saved list is and warns when the CLI itself calls it stale', () => {
    const ok = freshnessLine(cat({ fetchedAtMs: now - 2 * DAY }), 'Claude Code', now);
    expect(ok).toEqual({ text: "Claude Code's saved list, updated 2 days ago.", warn: false });
    const stale = freshnessLine(cat({ fetchedAtMs: now - 24 * DAY, stale: true }), 'Claude Code', now);
    expect(stale?.warn).toBe(true);
    expect(stale?.text).toContain('24 days ago');
    expect(stale?.text).toContain('may be out of date');
  });
  it('says live for a CLI that was asked, and flags the built-in list', () => {
    expect(freshnessLine(cat({ agent: 'agy' }), 'Antigravity', now)?.warn).toBe(false);
    expect(freshnessLine(cat({ source: 'fallback', note: 'Using the built-in model list: x' }), 'Codex', now)).toEqual({ text: 'Using the built-in model list: x', warn: true });
    expect(freshnessLine(cat({ installed: false }), 'Codex', now)).toBeNull();
  });
  it('names what the refresh button does', () => {
    expect(refreshTitle(cat({ fetchedAtMs: 1 }), 'Claude Code')).toContain('does not make Claude Code update it');
    expect(refreshTitle(cat({}), 'Antigravity')).toBe('Ask Antigravity for its models again');
    expect(refreshTitle(undefined, 'Codex')).toBe('Try Codex again');
  });
});

describe('droppedModelNotice', () => {
  it('explains why the saved model is gone', () => {
    expect(droppedModelNotice(undefined, 'claude-old', 'Claude Code')).toBe('claude-old is no longer offered by Claude Code, so the default model is used.');
    expect(droppedModelNotice(m('x', 'Fable 5.2', { needsUpdate: true, minCliVersion: '2.1.354' }), 'x', 'Claude Code')).toContain('needs Claude Code 2.1.354+');
  });
});

describe('listKey', () => {
  it('moves with the arrows and wraps', () => {
    expect(listKey('ArrowDown', 0, 3)).toEqual({ active: 1 });
    expect(listKey('ArrowDown', 2, 3)).toEqual({ active: 0 });
    expect(listKey('ArrowUp', 0, 3)).toEqual({ active: 2 });
  });
  it('Enter picks the active row, Escape closes, other keys are left to the search box', () => {
    expect(listKey('Enter', 1, 3)).toEqual({ active: 1, pick: true });
    expect(listKey('Escape', 1, 3)).toEqual({ active: 1, close: true });
    expect(listKey('a', 1, 3)).toBeNull();
  });
  it('does nothing on an empty list except closing', () => {
    expect(listKey('ArrowDown', 0, 0)).toBeNull();
    expect(listKey('Enter', 0, 0)).toBeNull();
    expect(listKey('Escape', 0, 0)).toEqual({ active: 0, close: true });
  });
});

describe('slider geometry', () => {
  const sizes = [2, 3, 4, 5, 6];
  it('puts each dot in the middle of its own equal segment', () => {
    for (const n of sizes) {
      const c = dotCenters(n);
      expect(c).toHaveLength(n);
      expect(c[0]).toBeCloseTo(50 / n);
      expect(c[n - 1]).toBeCloseTo(100 - 50 / n);
      const gap = c[1]! - c[0]!;
      for (let i = 1; i < n; i++) expect(c[i]! - c[i - 1]!).toBeCloseTo(gap);
      expect(gap).toBeCloseTo(100 / n);
    }
  });
  it('maps a pointer anywhere in a segment to that level, clamping outside', () => {
    for (const n of sizes) {
      for (let i = 0; i < n; i++) {
        for (const off of [0.01, 0.5, 0.99]) expect(levelAtFraction((i + off) / n, n)).toBe(i);
      }
      expect(levelAtFraction(-0.5, n)).toBe(0);
      expect(levelAtFraction(1, n)).toBe(n - 1);
      expect(levelAtFraction(7, n)).toBe(n - 1);
      expect(levelAtFraction(Number.NaN, n)).toBe(0);
    }
  });
  it('maps click and drag positions over a real track', () => {
    // A 200px track starting at x=40 with 5 levels: 40px per segment.
    expect([40, 79, 80, 119, 120, 159, 160, 199, 239, 500, -10].map((x) => levelAtPointer(x, 40, 200, 5))).toEqual([0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 0]);
    // Dragging left to right only ever moves to the next level at a segment boundary.
    const path = Array.from({ length: 201 }, (_, i) => levelAtPointer(40 + i, 40, 200, 5));
    expect(path.every((v, i) => i === 0 || v - path[i - 1]! === 0 || v - path[i - 1]! === 1)).toBe(true);
    expect(levelAtPointer(10, 0, 0, 5)).toBe(0);
  });
  it('fills the track up to the selected dot', () => {
    expect(fillShare(0, 5)).toBe(0);
    expect(fillShare(2, 5)).toBe(0.5);
    expect(fillShare(4, 5)).toBe(1);
    expect(fillShare(0, 1)).toBe(0);
  });
  it('steps with arrows and jumps with Home / End', () => {
    expect(sliderKey('ArrowRight', 1, 5)).toBe(2);
    expect(sliderKey('ArrowLeft', 0, 5)).toBe(0);
    expect(sliderKey('ArrowUp', 4, 5)).toBe(4);
    expect(sliderKey('Home', 3, 5)).toBe(0);
    expect(sliderKey('End', 1, 5)).toBe(4);
    expect(sliderKey('x', 1, 5)).toBeNull();
    expect(sliderKey('End', 0, 0)).toBeNull();
  });
});

describe('choosing keeps the popover open', () => {
  const memory = (): KV => { const d = new Map<string, string>(); return { get: (k) => d.get(k) ?? null, set: (k, v) => void d.set(k, v) }; };
  const setup = () => {
    const onChange = vi.fn();
    const close = vi.fn();
    const value = { agent: 'claude', model: 'claude-opus-5-5', effort: 'medium', fast: false };
    return { onChange, close, actions: createPickerActions({ value, onChange, kv: memory(), close }) };
  };
  it('picking a model applies it and does not close', () => {
    const { onChange, close, actions } = setup();
    actions.pickModel('claude', m('claude-sonnet-5-5', 'Sonnet 5.5'));
    expect(onChange).toHaveBeenCalledWith({ agent: 'claude', model: 'claude-sonnet-5-5', effort: 'medium', fast: false });
    actions.pickModel('claude', null);
    expect(onChange).toHaveBeenLastCalledWith({ agent: 'claude', model: '', effort: '', fast: false });
    expect(close).not.toHaveBeenCalled();
  });
  it('changing effort or fast mode applies at once and does not close', () => {
    const { onChange, close, actions } = setup();
    actions.setEffort('max');
    expect(onChange).toHaveBeenLastCalledWith({ agent: 'claude', model: 'claude-opus-5-5', effort: 'max', fast: false });
    actions.toggleFast();
    expect(onChange).toHaveBeenLastCalledWith({ agent: 'claude', model: 'claude-opus-5-5', effort: 'medium', fast: true });
    expect(close).not.toHaveBeenCalled();
  });
  it('Enter on a row picks without asking to close; only Escape asks', () => {
    expect(listKey('Enter', 0, 3)).toEqual({ active: 0, pick: true });
    expect(listKey('Enter', 0, 3)).not.toHaveProperty('close');
    expect(listKey('Escape', 0, 3)).toHaveProperty('close', true);
  });
});
