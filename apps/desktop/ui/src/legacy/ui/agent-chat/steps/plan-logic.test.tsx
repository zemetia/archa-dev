import type { ChatMessage } from '@archa/protocol';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import { resolvePlanState } from './plan-logic';
import { PlanCard } from './PlanCard';

const baseMsg = (overrides: Partial<ChatMessage>): ChatMessage => ({
  id: 'm1',
  docId: 'd1',
  runId: 'r1',
  ts: 1,
  role: 'tool',
  agent: 'claude',
  text: 'execute · 1 line',
  ...overrides,
});

describe('resolvePlanState', () => {
  it('returns pending, running, done statuses from meta.plan and meta.step', () => {
    const msgs: ChatMessage[] = [
      baseMsg({ id: 'p1', text: 'plan · 3 steps', plan: ['Inspect', 'Build', 'Check'] }),
      baseMsg({ id: 's1', text: 'execute · hero', step: 2 }),
    ];
    const resolved = resolvePlanState(msgs, true);
    expect(resolved).not.toBeNull();
    expect(resolved!.done).toBe(1);
    expect(resolved!.steps).toEqual([
      { text: 'Inspect', status: 'done' },
      { text: 'Build', status: 'running' },
      { text: 'Check', status: 'pending' },
    ]);
  });

  it('marks all steps done when turn finishes', () => {
    const msgs: ChatMessage[] = [
      baseMsg({ id: 'p1', text: 'plan · 2 steps', plan: ['A', 'B'] }),
    ];
    const resolved = resolvePlanState(msgs, false);
    expect(resolved!.steps.every((s) => s.status === 'done')).toBe(true);
  });

  it('falls back to parsing JSON detail on set_plan tool calls', () => {
    const msgs: ChatMessage[] = [
      baseMsg({
        id: 'p1',
        text: 'set_plan',
        detail: JSON.stringify({ steps: [{ title: 'Step 1' }, 'Step 2'] }),
      }),
    ];
    const resolved = resolvePlanState(msgs, true);
    expect(resolved!.steps).toEqual([
      { text: 'Step 1', status: 'running' },
      { text: 'Step 2', status: 'pending' },
    ]);
  });
});

describe('PlanCard', () => {
  it('renders status attributes for each step', () => {
    const plan = resolvePlanState(
      [
        baseMsg({ id: 'p1', text: 'plan · 3 steps', plan: ['One', 'Two', 'Three'] }),
        baseMsg({ id: 's1', text: 'execute · two', step: 2 }),
      ],
      true,
    )!;
    const html = renderToStaticMarkup(<PlanCard plan={plan} />);
    expect(html).toContain('data-status="done"');
    expect(html).toContain('data-status="running"');
    expect(html).toContain('data-status="pending"');
    expect(html).toContain('1/3');
  });
});
