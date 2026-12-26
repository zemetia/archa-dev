import { useState } from 'react';
import {
  BookOpen,
  Camera,
  Check,
  ChevronRight,
  ClipboardList,
  Code2,
  Copy,
  Crosshair,
  Flag,
  Globe,
  Layers,
  ListChecks,
  Loader2,
  Network,
  ScanSearch,
  Shapes,
  Wrench,
  X,
} from 'lucide-react';
import { formatElapsed, toolOf, type ChatMessage } from '@archa/protocol';
import { extractSvg, isSvgMarkup } from '@archa/formats';
import { assetUrl } from '../../../lib/asset-urls';
import { select, useStore } from '../../../lib/store';
import { cn } from '../../controls';
import { SvgBlock } from '../../SvgBlock';

/** "0.4s", "12s", "1m 05s": a step's duration. */
export const formatStepDuration = (ms: number) => (ms < 10_000 ? `${(ms / 1000).toFixed(1)}s` : formatElapsed(ms));

const TOOL_ICON: Record<string, typeof Wrench> = {
  execute: Code2,
  inspect: ScanSearch,
  screenshot: Camera,
  get_state: Layers,
  read_guide: BookOpen,
  browser: Globe,
  plan: ClipboardList,
  set_plan: ClipboardList,
  export_svg: Code2,
  place_svg: Shapes,
  delegate: Network,
  wait_workers: Network,
  tell_worker: Network,
  done: Flag,
  compare: ListChecks,
};

export type StepRowMessage = Pick<
  ChatMessage,
  'text' | 'detail' | 'result' | 'failed' | 'why' | 'durationMs' | 'images' | 'docId'
> & { nodeIds?: string[] };

/**
 * One tool call card. Collapsed: icon, what it did, the agent's one-line why, status and duration.
 * Expanded: the full input and what the tool returned.
 */
export function StepRow({ m, pending }: { m: StepRowMessage; pending: boolean }) {
  const [open, setOpen] = useState(false);
  const tool = toolOf(m.text);
  const Icon = TOOL_ICON[tool] ?? Wrench;
  const nodeIds = m.nodeIds ?? [];
  const expandable = !!(m.detail || m.result);
  const selectNodes = () => select(nodeIds.filter((id) => useStore.getState().doc?.get(id)).slice(0, 50));

  return (
    <div className="px-0.5">
      <button
        type="button"
        onClick={() => (expandable ? setOpen(!open) : nodeIds.length && selectNodes())}
        aria-expanded={expandable ? open : undefined}
        title={expandable ? (open ? 'Hide details' : 'Show what this step did') : m.text}
        className={cn(
          'group flex w-full items-start gap-1.5 rounded-md px-1 py-0.5 text-left text-[11.5px] text-fg-subtle hover:bg-panel-2 hover:text-fg-muted',
          open && 'text-fg-muted',
        )}
      >
        {expandable ? (
          <ChevronRight size={11} className={cn('mt-[3px] shrink-0 transition-transform', open && 'rotate-90')} />
        ) : (
          <span className="w-[11px] shrink-0" />
        )}
        <Icon size={11} className={cn('mt-[3px] shrink-0', m.failed && 'text-danger')} />
        <span className="min-w-0 flex-1">
          <span className="block truncate">{m.text}</span>
          {m.why && <span className="block truncate text-[10.5px] text-fg-subtle">{m.why}</span>}
        </span>
        <span className="mt-px flex shrink-0 items-center gap-1 text-[10px] tabular-nums">
          {pending && <Loader2 size={10} className="animate-spin" />}
          {m.failed && (
            <>
              <X size={10} className="text-danger" />
              <span className="text-danger">failed</span>
            </>
          )}
          {!pending && !m.failed && m.durationMs !== undefined && <span>{formatStepDuration(m.durationMs)}</span>}
        </span>
      </button>
      {!!m.images?.length && (
        <div className="mb-1 ml-[18px] mt-0.5 flex gap-1.5 overflow-x-auto">
          {m.images.map((src, i) => (
            <img
              key={src}
              src={assetUrl(src, m.docId, 'data')}
              alt={`What the agent saw, ${i + 1}`}
              title="What the agent saw"
              className="h-20 max-w-[180px] shrink-0 rounded-md border border-line object-cover object-top"
            />
          ))}
        </div>
      )}
      {open && (
        <div className="mb-1 ml-[18px] mt-0.5 space-y-1.5 rounded-lg border border-line bg-panel-2/60 p-1.5">
          {tool === 'place_svg' && m.detail && isSvgMarkup(m.detail) && extractSvg(m.detail) && (
            <SvgBlock code={extractSvg(m.detail)!} />
          )}
          {m.detail && <DetailBlock label={tool === 'execute' ? 'Code' : tool === 'place_svg' ? 'SVG' : 'Input'} text={m.detail} />}
          {m.result !== undefined ? (
            <DetailBlock label={m.failed ? 'Error' : 'Result'} text={m.result} danger={m.failed} />
          ) : (
            pending && (
              <div className="flex items-center gap-1.5 px-1 text-[10.5px] text-fg-subtle">
                <Loader2 size={10} className="animate-spin" />
                Waiting for the result…
              </div>
            )
          )}
          {nodeIds.length > 0 && (
            <button
              type="button"
              onClick={selectNodes}
              className="flex h-6 items-center gap-1 rounded-md px-1.5 text-[10.5px] text-fg-muted hover:bg-panel-3 hover:text-fg"
            >
              <Crosshair size={10} />
              Select {nodeIds.length === 1 ? 'the layer' : `${nodeIds.length} layers`}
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
        <button
          type="button"
          title="Copy"
          onClick={() => {
            void navigator.clipboard.writeText(text);
            setCopied(true);
            setTimeout(() => setCopied(false), 1200);
          }}
          className="flex h-5 w-5 items-center justify-center rounded hover:bg-panel-3 hover:text-fg"
        >
          {copied ? <Check size={10} /> : <Copy size={10} />}
        </button>
      </div>
      <pre
        className={cn(
          'max-h-64 select-text overflow-auto whitespace-pre-wrap break-words rounded-md bg-panel px-2 py-1.5 font-mono text-[10.5px] leading-relaxed',
          danger ? 'text-danger' : 'text-fg-muted',
        )}
      >
        {text}
      </pre>
    </div>
  );
}
