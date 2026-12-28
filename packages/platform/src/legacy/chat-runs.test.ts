import { personaColor } from '@archa/protocol';
import { describe, expect, it } from 'vitest';
import { createChatRuns, runAuthor } from './chat-runs';
import { randomPersona } from './personas';

const seeded = (seed = 1) => {
  let x = seed;
  return () => {
    x = (x * 1664525 + 1013904223) % 4294967296;
    return x / 4294967296;
  };
};

describe('randomPersona', () => {
  it('never returns a taken or active name', () => {
    const random = seeded(7);
    const used = new Set<string>();
    for (let i = 0; i < 40; i++) {
      const name = randomPersona(used, [], random);
      expect(used.has(name)).toBe(false);
      used.add(name);
    }
  });

  it('prefers a colour no active session uses', () => {
    const random = seeded(3);
    const active = ['Swift Heron', 'Quiet Falcon', 'Bright Otter'];
    const taken = new Set(active.map(personaColor));
    for (let i = 0; i < 20; i++) expect(taken.has(personaColor(randomPersona([], active, random)))).toBe(false);
  });
});

describe('createChatRuns', () => {
  const make = () => createChatRuns({ random: seeded(11) });

  it('starts a new conversation per send without a thread id', () => {
    const runs = make();
    const a = runs.start({ docId: 'd', agent: 'agy' });
    const b = runs.start({ docId: 'd', agent: 'agy' });
    expect(a.threadId).not.toBe(b.threadId);
    expect(a.runId).not.toBe(b.runId);
    expect(a.persona).not.toBe(b.persona);
  });

  it('keeps one persona for the whole life of a conversation', () => {
    const runs = make();
    const first = runs.start({ docId: 'd', agent: 'claude' });
    runs.finish(first.runId);
    const second = runs.start({ docId: 'd', agent: 'claude', threadId: first.threadId });
    expect(second.persona).toBe(first.persona);
    expect(second.runId).not.toBe(first.runId);
  });

  it('adopts the persona of a conversation loaded from history', () => {
    const runs = make();
    runs.adopt('thread-old', 'Amber Lynx');
    expect(runs.start({ docId: 'd', agent: 'agy', threadId: 'thread-old' }).persona).toBe('Amber Lynx');
    const other = runs.start({ docId: 'd', agent: 'agy' });
    expect(other.persona).not.toBe('Amber Lynx');
  });

  it('routes events by run id, and drops id-less events when ambiguous', () => {
    const runs = make();
    const a = runs.start({ docId: 'd', agent: 'agy' });
    expect(runs.resolve(undefined)).toBe(a);
    const b = runs.start({ docId: 'd', agent: 'claude' });
    expect(runs.resolve(a.runId)).toBe(a);
    expect(runs.resolve(b.runId)).toBe(b);
    expect(runs.resolve(undefined)).toBeUndefined();
  });

  it('finishing one run leaves the others running', () => {
    const runs = make();
    const a = runs.start({ docId: 'd', agent: 'agy' });
    const b = runs.start({ docId: 'd', agent: 'claude' });
    expect(runs.finish(a.runId)).toBe(true);
    expect(runs.list()).toEqual([b]);
    expect(runs.forDoc('d')).toEqual([b]);
    expect(runs.forThread(b.threadId)).toEqual([b]);
  });

  it('reserves a different conversation for every new chat (never one shared id)', () => {
    const runs = make();
    const a = runs.reserve();
    const b = runs.reserve();
    expect(a.threadId).not.toBe(b.threadId);
    expect(a.persona).not.toBe(b.persona);
    expect(runs.reserve(a.threadId)).toEqual(a);
    expect(runs.start({ docId: 'd', agent: 'agy', threadId: a.threadId }).persona).toBe(a.persona);
  });

  it('gives each conversation its own cursor identity', () => {
    const runs = make();
    const a = runs.start({ docId: 'd', agent: 'agy' });
    const b = runs.start({ docId: 'd', agent: 'agy' });
    expect(runAuthor(a).id).not.toBe(runAuthor(b).id);
    expect(runAuthor(a).name).toBe(a.persona);
  });
});
