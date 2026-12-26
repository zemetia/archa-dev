import { planState, toolOf, type ChatMessage } from '@archa/protocol';

export type PlanStepStatus = 'pending' | 'running' | 'done';

export interface ResolvedPlanStep {
  text: string;
  status: PlanStepStatus;
}

export interface ResolvedPlan {
  items: string[];
  steps: ResolvedPlanStep[];
  done: number;
  current: number;
}

/** Normalizes a `steps` JSON value into up to 8 trimmed step strings (max 120 chars each). */
function normalizeSteps(raw: unknown): string[] {
  if (!Array.isArray(raw)) return [];
  const out: string[] = [];
  for (const item of raw) {
    let text = '';
    if (typeof item === 'string') text = item;
    else if (item && typeof item === 'object') {
      const rec = item as Record<string, unknown>;
      for (const k of ['title', 'text', 'step', 'content', 'name']) {
        if (typeof rec[k] === 'string' && rec[k].trim()) {
          text = rec[k];
          break;
        }
      }
    }
    const clean = text.trim();
    if (clean) out.push(clean.slice(0, 120));
    if (out.length >= 8) break;
  }
  return out;
}

/** Fallback parser when a `set_plan` tool call arrives with JSON `detail` but without `meta.plan`. */
function extractFallbackPlan(messages: ChatMessage[]): { at: number; items: string[] } | null {
  for (let i = messages.length - 1; i >= 0; i--) {
    const m = messages[i]!;
    if (m.role !== 'tool') continue;
    if (m.plan?.length) return { at: i, items: m.plan };
    const tool = toolOf(m.text);
    if ((tool === 'set_plan' || tool === 'plan') && m.detail) {
      try {
        const parsed = JSON.parse(m.detail) as { steps?: unknown };
        const items = normalizeSteps(parsed.steps);
        if (items.length > 0) return { at: i, items };
      } catch {
        // Ignore malformed detail JSON.
      }
    }
  }
  return null;
}

/**
 * Resolves the active plan for a turn with explicit per-step status (`pending` | `running` | `done`).
 * Uses `@archa/protocol`'s `planState` first, and falls back to parsing `set_plan` JSON `detail`.
 */
export function resolvePlanState(messages: ChatMessage[], running: boolean): ResolvedPlan | null {
  const finished = !running;
  const base = planState(messages, finished);
  let items: string[];
  let done: number;
  let current: number;

  if (base) {
    items = base.items;
    done = base.done;
    current = base.current;
  } else {
    const fallback = extractFallbackPlan(messages);
    if (!fallback) return null;
    items = fallback.items;
    let cur = 0;
    for (const m of messages.slice(fallback.at + 1)) {
      if (m.role === 'tool' && typeof m.step === 'number') {
        cur = Math.max(cur, Math.min(items.length, m.step) - 1);
      }
    }
    done = finished ? items.length : cur;
    current = finished ? items.length : cur;
  }

  const steps: ResolvedPlanStep[] = items.map((text, i) => {
    if (i < done) return { text, status: 'done' };
    if (running && i === current) return { text, status: 'running' };
    return { text, status: 'pending' };
  });

  return { items, steps, done, current };
}
