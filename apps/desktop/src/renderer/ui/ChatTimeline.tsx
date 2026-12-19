import { useEffect, useRef, useState } from 'react';
import { BookOpen, Brain, Camera, Check, ChevronRight, Circle, ClipboardList, Code2, Copy, Crosshair, Flag, Globe, Layers, ListChecks, Loader2, Network, ScanSearch, Shapes, Wrench, X } from 'lucide-react';
import { formatElapsed, groupTurn, PHASE_LABEL, planState, toolOf, type ChatMessage, type PlanState, type StepItem, type TurnBlock } from '@archa/protocol';
import { extractSvg, isSvgMarkup } from '@archa/formats';
import { assetUrl } from '../lib/asset-urls';
import { select, useStore } from '../lib/store';
import { cn } from './controls';
import { SvgBlock } from './SvgBlock';

/*
 * The agent's turn as a timeline (blueprint AGENT_BRIDGE/08): a plan card, steps grouped under their
 * phase (Understand → Plan → Build → Check → Report), thinking rows that stream live and fold into
 * "Thought for 6s", and long tool output collapsed behind each step.
 */

/** A chat item as the thread shows it: own messages plus listen-mode activity (no run, may point at layers). */
export type TimelineItem = ChatMessage & { nodeIds: string[] };

/** "0.4s", "12s", "1m 05s": a step's duration. */
const dur = (ms: number) => (ms < 10_000 ? `${(ms / 1000).toFixed(1)}s` : formatElapsed(ms));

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

/** One turn: plan card, phase groups, replies. `render` draws messages that are not steps (replies, statuses…). */
export function Turn({ items, running, showThinking, render }: { items: TimelineItem[]; running: boolean; showThinking: boolean; render: (m: TimelineItem) => React.ReactNode }) {
  const visible = showThinking ? items : items.filter((m) => m.role !== 'thinking');
  const plan = planState(visible, !running);
  const blocks = groupTurn(visible) as Array<TurnBlock & { items?: Array<StepItem & { nodeIds?: string[] }>; message?: TimelineItem }>;
  return (
    <>
      {plan && <PlanCard plan={plan} running={running} />}
      {blocks.map((b, i) => (b.kind === 'phase'
        ? <PhaseGroup key={b.items[0]!.id} block={b} running={running && i === blocks.length - 1} />
        : <div key={b.message.id}>{render(b.message as TimelineItem)}</div>))}
    </>
  );
}

function PhaseGroup({ block, running }: { block: Extract<TurnBlock, { kind: 'phase' }>; running: boolean }) {
  const steps = block.items.filter((m) => m.role === 'tool');
  const total = block.items.reduce((t, m) => t + (m.role === 'tool' ? m.durationMs ?? 0 : m.elapsedMs ?? 0), 0);
  return (
    <div className="space-y-0.5">
      <div className="flex h-5 items-center gap-1.5 px-1 text-[10.5px] text-fg-subtle">
        <span className={cn('font-semibold text-fg-muted', running && 'text-agent')}>{PHASE_LABEL[block.phase]}</span>
        {steps.length > 0 && <span>· {steps.length} {steps.length === 1 ? 'step' : 'steps'}</span>}
        {total >= 1000 && <span className="tabular-nums">· {dur(total)}</span>}
      </div>
      {block.items.map((m) => (m.role === 'thinking'
        ? <ThinkingRow key={m.id} text={m.text} ms={m.elapsedMs ?? 0} />
        : <StepRow key={m.id} m={m as StepItem & { nodeIds?: string[] }} pending={running && m.result === undefined && !!m.callId} />))}
    </div>
  );
}

const TOOL_ICON: Record<string, typeof Wrench> = {
  execute: Code2, inspect: ScanSearch, screenshot: Camera, get_state: Layers, read_guide: BookOpen, browser: Globe, plan: ClipboardList, set_plan: ClipboardList,
  export_svg: Code2, place_svg: Shapes, delegate: Network, wait_workers: Network, tell_worker: Network, done: Flag, compare: ListChecks,
};

/**
 * One tool call. Collapsed: icon, what it did, the agent's one-line why, status and duration.
 * Expanded: the full input (the code an execute ran…) and what the tool returned.
 */
export function StepRow({ m, pending }: { m: Pick<ChatMessage, 'text' | 'detail' | 'result' | 'failed' | 'why' | 'durationMs' | 'images' | 'docId'> & { nodeIds?: string[] }; pending: boolean }) {
  const [open, setOpen] = useState(false);
  const tool = toolOf(m.text);
  const Icon = TOOL_ICON[tool] ?? Wrench;
  const nodeIds = m.nodeIds ?? [];
  const expandable = !!(m.detail || m.result);
  const selectNodes = () => select(nodeIds.filter((id) => useStore.getState().doc?.get(id)).slice(0, 50));
  return (
    <div className="px-0.5">
      <button onClick={() => (expandable ? setOpen(!open) : nodeIds.length && selectNodes())} aria-expanded={expandable ? open : undefined}
        title={expandable ? (open ? 'Hide details' : 'Show what this step did') : m.text}
        className={cn('group flex w-full items-start gap-1.5 rounded-md px-1 py-0.5 text-left text-[11.5px] text-fg-subtle hover:bg-panel-2 hover:text-fg-muted', open && 'text-fg-muted')}>
        {expandable
          ? <ChevronRight size={11} className={cn('mt-[3px] shrink-0 transition-transform', open && 'rotate-90')} />
          : <span className="w-[11px] shrink-0" />}
        <Icon size={11} className={cn('mt-[3px] shrink-0', m.failed && 'text-danger')} />
        <span className="min-w-0 flex-1">
          <span className="block truncate">{m.text}</span>
          {m.why && <span className="block truncate text-[10.5px] text-fg-subtle">{m.why}</span>}
        </span>
        <span className="mt-px flex shrink-0 items-center gap-1 text-[10px] tabular-nums">
          {pending && <Loader2 size={10} className="animate-spin" />}
          {m.failed && <><X size={10} className="text-danger" /><span className="text-danger">failed</span></>}
          {!pending && !m.failed && m.durationMs !== undefined && <span>{dur(m.durationMs)}</span>}
        </span>
      </button>
      {/* What the agent saw on a web page (browser / capture screenshots), shown without opening the step. */}
      {!!m.images?.length && (
        <div className="mb-1 ml-[18px] mt-0.5 flex gap-1.5 overflow-x-auto">
          {m.images.map((src, i) => (
            <img key={src} src={assetUrl(src, m.docId, 'data')} alt={`What the agent saw, ${i + 1}`} title="What the agent saw" className="h-20 max-w-[180px] shrink-0 rounded-md border border-line object-cover object-top" />
          ))}
        </div>
      )}
      {open && (
        <div className="mb-1 ml-[18px] mt-0.5 space-y-1.5 rounded-lg border border-line bg-panel-2/60 p-1.5">
          {tool === 'place_svg' && m.detail && isSvgMarkup(m.detail) && extractSvg(m.detail) && <SvgBlock code={extractSvg(m.detail)!} />}
          {m.detail && <DetailBlock label={tool === 'execute' ? 'Code' : tool === 'place_svg' ? 'SVG' : 'Input'} text={m.detail} />}
          {m.result !== undefined
            ? <DetailBlock label={m.failed ? 'Error' : 'Result'} text={m.result} danger={m.failed} />
            : pending && <div className="flex items-center gap-1.5 px-1 text-[10.5px] text-fg-subtle"><Loader2 size={10} className="animate-spin" />Waiting for the result…</div>}
          {nodeIds.length > 0 && (
            <button onClick={selectNodes} className="flex h-6 items-center gap-1 rounded-md px-1.5 text-[10.5px] text-fg-muted hover:bg-panel-3 hover:text-fg">
              <Crosshair size={10} />Select {nodeIds.length === 1 ? 'the layer' : `${nodeIds.length} layers`}
            </button>
          )}
        </div>
      )}
    </div>
  );
}

function DetailBlock({ label, text, danger }: { label: string; text: string; danger?: boolean }) {
  const [copied, setCopied] = useState(false);
  return (
    <div>
      <div className="flex h-5 items-center px-1 text-[10px] font-semibold uppercase tracking-wide text-fg-subtle">
        <span className="flex-1">{label}</span>
        <button title="Copy" onClick={() => { void navigator.clipboard.writeText(text); setCopied(true); setTimeout(() => setCopied(false), 1200); }}
          className="flex h-5 w-5 items-center justify-center rounded hover:bg-panel-3 hover:text-fg">{copied ? <Check size={10} /> : <Copy size={10} />}</button>
      </div>
      <pre className={cn('max-h-64 select-text overflow-auto whitespace-pre-wrap break-words rounded-md bg-panel px-2 py-1.5 font-mono text-[10.5px] leading-relaxed', danger ? 'text-danger' : 'text-fg-muted')}>{text}</pre>
    </div>
  );
}

/** A finished thinking block: one line "Thought for 6s"; expands to the model's own summary when it gave one. */
export function ThinkingRow({ text, ms }: { text: string; ms: number }) {
  const [open, setOpen] = useState(false);
  const label = `Thought for ${formatElapsed(Math.max(ms, 1000))}`;
  return (
    <div className="px-0.5">
      <button onClick={() => text && setOpen(!open)} aria-expanded={text ? open : undefined} disabled={!text}
        title={text ? (open ? 'Hide thinking' : 'Show what the agent thought') : 'The model did not share its thinking for this step'}
        className="flex w-full items-center gap-1.5 rounded-md px-1 py-0.5 text-left text-[11px] italic text-fg-subtle enabled:hover:bg-panel-2 enabled:hover:text-fg-muted">
        {text ? <ChevronRight size={11} className={cn('shrink-0 transition-transform', open && 'rotate-90')} /> : <span className="w-[11px] shrink-0" />}
        <Brain size={11} className="shrink-0" />
        <span className="truncate tabular-nums">{label}</span>
      </button>
      {open && <div className="mb-1 ml-[18px] mt-0.5 select-text whitespace-pre-wrap border-l border-line pl-2.5 text-[11px] leading-relaxed text-fg-subtle">{text}</div>}
    </div>
  );
}

/**
 * Thinking that is still streaming: a fixed-height window on its latest lines (no layout jump while it
 * grows), labelled "Thinking…" with a live timer; the header folds it.
 */
export function LiveThinking({ text, startedAt }: { text: string; startedAt: number }) {
  const [open, setOpen] = useState(true);
  const [now, setNow] = useState(() => Date.now());
  const body = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const t = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(t);
  }, []);
  // Braces matter: an effect must not return a value.
  useEffect(() => { if (body.current) body.current.scrollTop = body.current.scrollHeight; }, [text, open]);
  return (
    <div className="px-0.5">
      <button onClick={() => setOpen(!open)} aria-expanded={open} title={open ? 'Fold thinking' : 'Show thinking'}
        className="flex w-full items-center gap-1.5 rounded-md px-1 py-0.5 text-left text-[11px] italic text-fg-muted hover:bg-panel-2">
        <ChevronRight size={11} className={cn('shrink-0 transition-transform', open && 'rotate-90')} />
        <Loader2 size={11} className="shrink-0 animate-spin text-agent" />
        <span>Thinking…</span>
        <span className="not-italic tabular-nums text-fg-subtle">{formatElapsed(now - startedAt)}</span>
      </button>
      {open && (
        <div ref={body} className="ml-[18px] mt-0.5 h-[72px] select-text overflow-hidden whitespace-pre-wrap border-l border-line pl-2.5 text-[11px] leading-[18px] text-fg-subtle [mask-image:linear-gradient(to_bottom,transparent,black_30%)]">
          {text}
        </div>
      )}
    </div>
  );
}

/** The plan the agent set for a larger task; items tick off as later calls move past them. */
function PlanCard({ plan, running }: { plan: PlanState; running: boolean }) {
  return (
    <div className="mx-0.5 rounded-lg border border-line bg-panel-2/50 px-2.5 py-2">
      <div className="mb-1 flex items-center gap-1.5 text-[11px] font-semibold text-fg-muted">
        <ClipboardList size={11} />Plan
        <span className="font-normal tabular-nums text-fg-subtle">{plan.done}/{plan.items.length}</span>
      </div>
      <ol className="space-y-0.5">
        {plan.items.map((item, i) => {
          const done = i < plan.done;
          const current = running && i === plan.current && !done;
          return (
            <li key={i} className={cn('flex items-start gap-1.5 text-[11.5px] leading-snug', done ? 'text-fg-subtle' : current ? 'text-fg' : 'text-fg-muted')}>
              {done ? <Check size={11} className="mt-[2px] shrink-0 text-ok" /> : current ? <Loader2 size={11} className="mt-[2px] shrink-0 animate-spin text-agent" /> : <Circle size={11} className="mt-[2px] shrink-0" />}
              <span className={cn(done && 'line-through decoration-fg-subtle/50')}>{item}</span>
            </li>
          );
        })}
      </ol>
    </div>
  );
}
