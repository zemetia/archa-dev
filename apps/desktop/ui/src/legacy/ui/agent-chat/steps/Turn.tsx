import type { ReactNode } from 'react';
import { groupTurn, PHASE_LABEL, type ChatMessage, type StepItem, type TurnBlock } from '@archa/protocol';
import { cn } from '../../controls';
import { resolvePlanState } from './plan-logic';
import { PlanCard } from './PlanCard';
import { formatStepDuration, StepRow } from './StepRow';
import { ThinkingRow } from './ThinkingRow';

/** A chat item as the thread shows it: own messages plus listen-mode activity (no run, may point at layers). */
export type TimelineItem = ChatMessage & { nodeIds: string[] };

/** Consecutive messages of one run (after its user message) form a turn; anything else stands alone. */
export function turnsOf(items: TimelineItem[]): Array<{ key: string; runId: string | null; items: TimelineItem[] }> {
  const out: Array<{ key: string; runId: string | null; items: TimelineItem[] }> = [];
  for (const m of items) {
    const runId = m.role !== 'user' && m.runId ? m.runId : null;
    const prev = out.at(-1);
    if (runId && prev?.runId === runId) prev.items.push(m);
    else out.push({ key: m.id, runId, items: [m] });
  }
  return out;
}

/** One turn: phase groups and replies (the active plan is pinned sticky above the chat scroller). */
export function Turn({
  items,
  running,
  showThinking,
  showPlan = false,
  render,
}: {
  items: TimelineItem[];
  running: boolean;
  showThinking: boolean;
  showPlan?: boolean;
  render: (m: TimelineItem) => ReactNode;
}) {
  const visible = showThinking ? items : items.filter((m) => m.role !== 'thinking');
  const plan = showPlan ? resolvePlanState(visible, running) : null;
  const blocks = groupTurn(visible) as Array<
    TurnBlock & { items?: Array<StepItem & { nodeIds?: string[] }>; message?: TimelineItem }
  >;

  return (
    <>
      {plan && <PlanCard plan={plan} />}
      {blocks.map((b, i) =>
        b.kind === 'phase' ? (
          <PhaseGroup key={b.items[0]!.id} block={b} running={running && i === blocks.length - 1} />
        ) : (
          <div key={b.message.id}>{render(b.message as TimelineItem)}</div>
        ),
      )}
    </>
  );
}

function PhaseGroup({
  block,
  running,
}: {
  block: Extract<TurnBlock, { kind: 'phase' }>;
  running: boolean;
}) {
  const steps = block.items.filter((m) => m.role === 'tool');
  const total = block.items.reduce(
    (t, m) => t + (m.role === 'tool' ? m.durationMs ?? 0 : m.elapsedMs ?? 0),
    0,
  );
  return (
    <div className="space-y-0.5">
      <div className="flex h-5 items-center gap-1.5 px-1 text-[10.5px] text-fg-subtle">
        <span className={cn('font-semibold text-fg-muted', running && 'text-agent')}>
          {PHASE_LABEL[block.phase]}
        </span>
        {steps.length > 0 && (
          <span>
            · {steps.length} {steps.length === 1 ? 'step' : 'steps'}
          </span>
        )}
        {total >= 1000 && <span className="tabular-nums">· {formatStepDuration(total)}</span>}
      </div>
      {block.items.map((m) =>
        m.role === 'thinking' ? (
          <ThinkingRow key={m.id} text={m.text} ms={m.elapsedMs ?? 0} />
        ) : (
          <StepRow
            key={m.id}
            m={m as StepItem & { nodeIds?: string[] }}
            pending={running && m.result === undefined && !!m.callId}
          />
        ),
      )}
    </div>
  );
}
