import { useState } from 'react';
import { Check, ChevronDown, Circle, ClipboardList, Loader2 } from 'lucide-react';
import { cn } from '../../controls';
import type { PlanStepStatus, ResolvedPlan } from './plan-logic';

const STATUS_LABEL: Record<PlanStepStatus, string> = {
  pending: 'Waiting',
  running: 'Running',
  done: 'Done',
};

/**
 * Compact, collapsible step plan card for `set_plan` calls.
 * When `sticky` is true, renders as a pinned bar above the chat scroller so it stays visible while scrolling.
 */
export function PlanCard({
  plan,
  sticky = false,
  defaultCollapsed = false,
}: {
  plan: ResolvedPlan;
  sticky?: boolean;
  defaultCollapsed?: boolean;
}) {
  const [collapsed, setCollapsed] = useState(defaultCollapsed);
  const activeStep = plan.steps.find((s) => s.status === 'running') ?? plan.steps.find((s) => s.status === 'pending');

  return (
    <div
      data-testid="plan-card"
      data-sticky={sticky ? 'true' : 'false'}
      data-collapsed={collapsed ? 'true' : 'false'}
      className={cn(
        sticky
          ? 'shrink-0 border-b border-line bg-panel px-3 py-1.5'
          : 'mx-0.5 rounded-lg border border-line bg-panel-2/50 px-2.5 py-2',
      )}
    >
      <button
        type="button"
        aria-expanded={!collapsed}
        onClick={() => setCollapsed((v) => !v)}
        className="flex w-full items-center gap-1.5 rounded-md px-0.5 py-0.5 text-left text-[11px] font-semibold text-fg-muted hover:text-fg"
      >
        <ClipboardList size={11} className="shrink-0 text-accent-fg" />
        <span className="shrink-0">Plan</span>
        <span className="shrink-0 font-normal tabular-nums text-fg-subtle">
          {plan.done}/{plan.steps.length}
        </span>
        {collapsed && activeStep && (
          <span className="min-w-0 flex-1 truncate font-normal text-fg-subtle">
            · {activeStep.text}
          </span>
        )}
        {!collapsed && <span className="flex-1" />}
        <ChevronDown
          size={12}
          className={cn('shrink-0 text-fg-subtle transition-transform', collapsed && '-rotate-90')}
        />
      </button>
      {!collapsed && (
        <ol className="mt-1 max-h-32 space-y-0.5 overflow-y-auto pr-0.5">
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
              <span className={cn('min-w-0 flex-1 truncate', step.status === 'done' && 'line-through decoration-fg-subtle/50')}>
                {step.text}
              </span>
            </li>
          ))}
        </ol>
      )}
    </div>
  );
}
