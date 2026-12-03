import { STEP_FIELDS, TOOLS } from '@archa/protocol';
import { describe, expect, it } from 'vitest';
import { z } from 'zod';
import { ADAPTERS, agyToolsNote, runEnv, stepMeta, type AgentEvent } from '../src/agent-adapters';

/* Thinking and step metadata in the agent streams (blueprint AGENT_BRIDGE/08). */

const adapter = (id: string) => ADAPTERS.find((a) => a.id === id)!;
const mcp = { command: 'node', args: ['archa.cjs', 'mcp'], env: {} };
const feed = (id: string, lines: unknown[]): AgentEvent[] => {
  const p = adapter(id).parser();
  return lines.flatMap((l) => p.line(JSON.stringify(l)));
};
const se = (event: unknown) => ({ type: 'stream_event', event });

describe('Claude thinking stream', () => {
  it('streams a summarised thinking block, then closes it with its text and duration', () => {
    const ev = feed('claude', [
      se({ type: 'message_start' }),
      se({ type: 'content_block_start', index: 0, content_block: { type: 'thinking', thinking: '' } }),
      se({ type: 'content_block_delta', index: 0, delta: { type: 'thinking_delta', thinking: 'The hero sets ' } }),
      se({ type: 'content_block_delta', index: 0, delta: { type: 'thinking_delta', thinking: 'the type scale.' } }),
      se({ type: 'content_block_delta', index: 0, delta: { type: 'signature_delta', signature: 'abc' } }),
      se({ type: 'content_block_stop', index: 0 }),
      se({ type: 'content_block_start', index: 1, content_block: { type: 'text', text: '' } }),
      se({ type: 'content_block_delta', index: 1, delta: { type: 'text_delta', text: 'Building' } }),
      se({ type: 'content_block_stop', index: 1 }),
    ]);
    expect(ev.filter((e) => e.kind === 'thinking').map((e) => (e as { text: string }).text)).toEqual(['The hero sets ', 'The hero sets the type scale.']);
    const thought = ev.find((e) => e.kind === 'thought') as { text: string; ms: number };
    expect(thought.text).toBe('The hero sets the type scale.');
    expect(thought.ms).toBeGreaterThanOrEqual(0);
    // Text after the block still streams as the reply; the text block's stop does not close a thinking block.
    expect(ev.filter((e) => e.kind === 'thought')).toHaveLength(1);
    expect(ev.at(-1)).toEqual({ kind: 'delta', text: 'Building' });
  });

  it('an omitted display (empty deltas) still yields one timed block, with no invented text', () => {
    const ev = feed('claude', [
      se({ type: 'content_block_start', index: 0, content_block: { type: 'thinking', thinking: '' } }),
      se({ type: 'content_block_delta', index: 0, delta: { type: 'thinking_delta', thinking: '', estimated_tokens: 50 } }),
      se({ type: 'content_block_stop', index: 0 }),
    ]);
    expect(ev.filter((e) => e.kind === 'thinking')).toHaveLength(0);
    expect(ev).toEqual([expect.objectContaining({ kind: 'thought', text: '' })]);
  });

  it('asks the CLI for summarised adaptive thinking and the turn effort', () => {
    const b = adapter('claude').build({ prompt: 'p', mcp, mcpConfigFile: 'c', effort: 'low' });
    expect(b.args).toEqual(expect.arrayContaining(['--thinking', 'adaptive', '--thinking-display', 'summarized', '--effort', 'low']));
    const warm = adapter('claude').warm!;
    expect(JSON.parse(warm.effort!('medium'))).toMatchObject({ type: 'control_request', request: { subtype: 'apply_flag_settings', settings: { effortLevel: 'medium' } } });
  });
});

describe('Codex reasoning', () => {
  it('turns a reasoning item into a timed thought', () => {
    const ev = feed('codex', [
      { type: 'item.started', item: { id: 'r1', type: 'reasoning', text: '' } },
      { type: 'item.completed', item: { id: 'r1', type: 'reasoning', text: '**Planning the grid**' } },
    ]);
    expect(ev).toEqual([expect.objectContaining({ kind: 'thought', text: '**Planning the grid**' })]);
  });

  it('passes the effort as a config override', () => {
    expect(adapter('codex').build({ prompt: 'p', mcp, mcpConfigFile: 'c', effort: 'high' }).args).toEqual(expect.arrayContaining(['-c', 'model_reasoning_effort="high"']));
  });
});

describe('step metadata on tool calls', () => {
  it('carries why, phase, step and a plan into the tool event', () => {
    const ev = feed('claude', [
      { type: 'assistant', message: { content: [
        { type: 'tool_use', id: 't1', name: 'mcp__archadev__set_plan', input: { steps: ['Structure', 'Hero'], why: 'Page needs a skeleton first' } },
        { type: 'tool_use', id: 't2', name: 'mcp__archadev__execute', input: { code: '// hero\nx()', why: 'Hero sets the scale', phase: 'build', step: 2 } },
      ] } },
    ]);
    const tools = ev.filter((e) => e.kind === 'tool') as Array<{ text: string; meta?: unknown }>;
    expect(tools[0]).toMatchObject({ text: 'plan · 2 steps', meta: { plan: ['Structure', 'Hero'], why: 'Page needs a skeleton first' } });
    expect(tools[1]).toMatchObject({ meta: { why: 'Hero sets the scale', phase: 'build', step: 2 } });
  });

  it('drops values the agent got wrong instead of trusting them', () => {
    expect(stepMeta({ why: '  two\n lines ', phase: 'dance', step: 42 })).toEqual({ why: 'two lines' });
    expect(stepMeta({ code: 'x' })).toBeUndefined();
    expect(stepMeta({ steps: '["Hero","Menu"]' })).toEqual({ plan: ['Hero', 'Menu'] });
    expect(stepMeta({ phase: ' Build ', step: '2' })).toEqual({ phase: 'build', step: 2 });
    // Gemini sometimes sends plan items as objects.
    expect(stepMeta({ steps: [{ status: 'in_progress', title: 'Tokens and shell' }, { title: 'Hero' }] })).toEqual({ plan: ['Tokens and shell', 'Hero'] });
  });

  it('never rejects a call over its step labels (a rejected call costs a model round trip)', () => {
    const fields = z.object(STEP_FIELDS);
    expect(fields.safeParse({ why: 'x'.repeat(400), phase: 'Understand', step: 'Understand requirements' }).success).toBe(true);
    expect(fields.safeParse({ step: 3 }).success).toBe(true);
    expect(z.object(TOOLS.set_plan.input).safeParse({ steps: [{ status: 'pending', title: 'Hero' }, 'x'.repeat(200)] }).success).toBe(true);
  });
});

describe('browser tool gating for research', () => {
  it('omits browser from agy tool list unless research is requested, while keeping place_image', () => {
    expect(agyToolsNote(false)).not.toContain('browser {');
    expect(agyToolsNote(false)).toContain('place_image {');
    expect(agyToolsNote(true)).toContain('browser {');

    const warmMsg = JSON.parse(adapter('agy').warm!.message('Design a landing page', { first: true, resumed: false, research: false })) as { event: string; message: { content: string } };
    expect(warmMsg.message.content).not.toContain('browser {');
    expect(warmMsg.message.content).toContain('place_image {');

    const researchMsg = JSON.parse(adapter('agy').warm!.message('Look at https://stripe.com', { first: true, resumed: false, research: true })) as { event: string; message: { content: string } };
    expect(researchMsg.message.content).toContain('browser {');
  });

  it('excludes mcp__archadev__browser from Claude allowedTools when research is false', () => {
    const plain = adapter('claude').build({ prompt: 'p', mcp, mcpConfigFile: 'c', research: false });
    const allowedPlain = plain.args[plain.args.indexOf('--allowedTools') + 1]!;
    expect(allowedPlain).not.toContain('mcp__archadev__browser');
    expect(allowedPlain).toContain('mcp__archadev__place_image');

    const res = adapter('claude').build({ prompt: 'p', mcp, mcpConfigFile: 'c', research: true });
    const allowedRes = res.args[res.args.indexOf('--allowedTools') + 1]!;
    expect(allowedRes).toContain('mcp__archadev__browser');
  });
});

describe('run environment', () => {
  it('drops the variables of a host IDE so its global agy hooks stay idle during design runs', () => {
    expect(runEnv({ PATH: '/bin', ORCA_AGENT_HOOK_PORT: '1', orca_pane_key: 'x', ARCHA_HOME: '/h' })).toEqual({ PATH: '/bin', ARCHA_HOME: '/h' });
  });
});

describe('agy setup turn', () => {
  it('carries the designer brief and asks for one word without tools', () => {
    const line = JSON.parse(adapter('agy').warm!.prime!()) as { event: string; message: { content: string } };
    expect(line.event).toBe('user');
    expect(line.message.content).toContain('You are designing inside ArchaDev');
    expect(line.message.content).toMatch(/Do not call any tool.*reply with exactly: Ready\./);
    expect(line.message.content).not.toContain('browser {');
    // The first real message after it goes without the brief.
    expect(adapter('agy').warm!.message('Design a page', { first: false, resumed: false })).not.toContain('You are designing inside ArchaDev');
  });
});
