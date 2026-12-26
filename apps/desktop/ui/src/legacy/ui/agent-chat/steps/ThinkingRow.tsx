import { useEffect, useRef, useState } from 'react';
import { Brain, ChevronRight, Loader2 } from 'lucide-react';
import { formatElapsed } from '@archa/protocol';
import { cn } from '../../controls';

/** A finished thinking block: one line "Thought for 6s"; expands to the model's own summary when available. */
export function ThinkingRow({ text, ms }: { text: string; ms: number }) {
  const [open, setOpen] = useState(false);
  const label = `Thought for ${formatElapsed(Math.max(ms, 1000))}`;
  return (
    <div className="px-0.5">
      <button
        type="button"
        onClick={() => text && setOpen(!open)}
        aria-expanded={text ? open : undefined}
        disabled={!text}
        title={text ? (open ? 'Hide thinking' : 'Show what the agent thought') : 'The model did not share its thinking for this step'}
        className="flex w-full items-center gap-1.5 rounded-md px-1 py-0.5 text-left text-[11px] italic text-fg-subtle enabled:hover:bg-panel-2 enabled:hover:text-fg-muted"
      >
        {text ? <ChevronRight size={11} className={cn('shrink-0 transition-transform', open && 'rotate-90')} /> : <span className="w-[11px] shrink-0" />}
        <Brain size={11} className="shrink-0" />
        <span className="truncate tabular-nums">{label}</span>
      </button>
      {open && (
        <div className="mb-1 ml-[18px] mt-0.5 select-text whitespace-pre-wrap border-l border-line pl-2.5 text-[11px] leading-relaxed text-fg-subtle">
          {text}
        </div>
      )}
    </div>
  );
}

/**
 * Thinking that is still streaming: a fixed-height window on its latest lines (no layout jump while it
 * grows), labelled "Thinking…" with a live timer.
 */
export function LiveThinking({ text, startedAt }: { text: string; startedAt: number }) {
  const [open, setOpen] = useState(true);
  const [now, setNow] = useState(() => Date.now());
  const body = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const t = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(t);
  }, []);

  useEffect(() => {
    if (body.current) body.current.scrollTop = body.current.scrollHeight;
  }, [text, open]);

  return (
    <div className="px-0.5">
      <button
        type="button"
        onClick={() => setOpen(!open)}
        aria-expanded={open}
        title={open ? 'Fold thinking' : 'Show thinking'}
        className="flex w-full items-center gap-1.5 rounded-md px-1 py-0.5 text-left text-[11px] italic text-fg-muted hover:bg-panel-2"
      >
        <ChevronRight size={11} className={cn('shrink-0 transition-transform', open && 'rotate-90')} />
        <Loader2 size={11} className="shrink-0 animate-spin text-agent" />
        <span>Thinking…</span>
        <span className="not-italic tabular-nums text-fg-subtle">{formatElapsed(now - startedAt)}</span>
      </button>
      {open && (
        <div
          ref={body}
          className="ml-[18px] mt-0.5 h-[72px] select-text overflow-hidden whitespace-pre-wrap border-l border-line pl-2.5 text-[11px] leading-[18px] text-fg-subtle [mask-image:linear-gradient(to_bottom,transparent,black_30%)]"
        >
          {text}
        </div>
      )}
    </div>
  );
}
