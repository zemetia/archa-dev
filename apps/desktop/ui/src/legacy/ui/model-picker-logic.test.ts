import type { AgentModel } from '@archa/protocol';
import { describe, expect, it } from 'vitest';
import {
  effectiveEffort, groupModels, keys, loadPrefs, savePick, searchModels, selectable, triggerLabel, type KV, type PickerEntry,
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
