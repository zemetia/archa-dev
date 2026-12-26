import { Check, Circle, ClipboardList, Loader2 } from 'lucide-react';
import { cn } from '../../controls';
import type { PlanStepStatus, ResolvedPlan } from './plan-logic';

const STATUS_LABEL: Record<PlanStepStatus, string> = {
  pending: 'Waiting',
  running: 'Running',
  done: 'Done',
};

/** Realtime step plan card for `set_plan` calls, showing pending / running / done per step. */
export function PlanCard({ plan }: { plan: ResolvedPlan }) {
  return (
    <div className="mx-0.5 rounded-lg border border-line bg-panel-2/50 px-2.5 py-2" data-testid="plan-card">
      <div className="mb-1 flex items-center gap-1.5 text-[11px] font-semibold text-fg-muted">
        <ClipboardList size={11} />
        <span>Plan</span>
        <span className="font-normal tabular-nums text-fg-subtle">
          {plan.done}/{plan.steps.length}
        </span>
      </div>
      <ol className="space-y-0.5">
        {plan.steps.map((step, i) => (
          <li
            key={i}
            data-status={step.status}
            aria-label={`${step.text} (${STATUS_LABEL[step.status]})`}
            className={cn(
              'flex items-start gap-1.5 text-[11.5px] leading-snug',
              step.status === 'done'
                ? 'text-fg-subtle'
                : step.status === 'running'
                  ? 'text-fg'
                  : 'text-fg-muted',
            )}
          >
            {step.status === 'done' ? (
              <Check size={11} className="mt-[2px] shrink-0 text-ok" />
            ) : step.status === 'running' ? (
              <Loader2 size={11} className="mt-[2px] shrink-0 animate-spin text-agent" />
            ) : (
              <Circle size={11} className="mt-[2px] shrink-0" />
            )}
            <span className={cn('min-w-0 flex-1', step.status === 'done' && 'line-through decoration-fg-subtle/50')}>
              {step.text}
            </span>
          </li>
        ))}
      </ol>
    </div>
  );
}
