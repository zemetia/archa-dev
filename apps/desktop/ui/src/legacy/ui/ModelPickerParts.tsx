import type { ReactNode } from 'react';
import { Check, Copy, Search, Zap } from 'lucide-react';
import { cn } from './controls';
import { effortLabel, FAST_NOTE, fillShare, levelAtPointer, sliderKey } from './model-picker-logic';

/* Presentational pieces of the model picker, kept separate so they can be rendered and checked on their own. */

export function SearchBox({ value, onChange, listId, activeId, inputRef }: {
  value: string; onChange: (v: string) => void; listId: string; activeId?: string | undefined; inputRef?: React.Ref<HTMLInputElement>;
}) {
  return (
    <div className="flex items-center gap-2 border-b border-line px-3 py-2">
      <Search size={13} className="shrink-0 text-fg-subtle" />
      <input ref={inputRef} value={value} onChange={(e) => onChange(e.target.value)} placeholder="Search all models and agents..." spellCheck={false}
        role="combobox" aria-expanded aria-autocomplete="list" aria-controls={listId} aria-activedescendant={activeId} aria-label="Search all models and agents"
        className="min-w-0 flex-1 bg-transparent text-[12px] text-fg outline-none placeholder:text-fg-subtle" />
    </div>
  );
}

export function Row({ id, title, detail, note, noteTitle, icon, selected, active, disabled, onPick, onHover }: {
  id?: string | undefined; title: string; detail?: string | undefined; note?: string | undefined; noteTitle?: string | undefined; icon?: ReactNode; selected: boolean; active?: boolean; disabled?: boolean;
  onPick: () => void; onHover?: () => void;
}) {
  return (
    <button id={id} type="button" role="option" aria-selected={selected} aria-disabled={disabled} tabIndex={-1} disabled={disabled} onMouseEnter={onHover} onClick={onPick}
      className={cn('flex w-full items-start gap-2 rounded-lg px-2 py-1.5 text-left', active && !disabled && 'bg-accent-soft', disabled && 'cursor-not-allowed')}>
      {icon && <span className="mt-[3px] flex shrink-0">{icon}</span>}
      <span className="min-w-0 flex-1">
        <span className="flex items-center gap-1.5">
          <span className={cn('truncate text-[12px]', selected || active ? 'font-medium text-fg' : 'text-fg-muted')}>{title}</span>
          {note && <span title={noteTitle} className="shrink-0 rounded bg-panel px-1 py-px text-[9.5px] text-fg-subtle">{note}</span>}
        </span>
        {detail && <span className="block truncate text-[10.5px] text-fg-subtle">{detail}</span>}
      </span>
      <Check size={12} className={cn('mt-[3px] shrink-0 text-accent-fg', !selected && 'invisible')} />
    </button>
  );
}

export function Notice({ title, body, action, onAction }: { title: string; body: string; action?: string; onAction?: () => void }) {
  return (
    <div className="px-3 py-6 text-[11.5px]">
      <div className="font-medium text-fg">{title}</div>
      <p className="mt-1 leading-snug text-fg-subtle">{body}</p>
      {action && <button type="button" onClick={onAction} className="mt-2 rounded-md bg-panel px-2 py-1 text-fg hover:bg-panel-3">{action}</button>}
    </div>
  );
}

/** Update guidance only: shows the command, never runs it. */
export function UpdateHint({ command, label, copied, onCopied }: { command: string | undefined; label: string; copied: boolean; onCopied: () => void }) {
  return (
    <div className="mx-1 mb-1 rounded-lg bg-panel px-2.5 py-2 text-[11px] text-fg-muted">
      {command ? (
        <>
          <div>Run this in a terminal to update {label}:</div>
          <div className="mt-1 flex items-center gap-2">
            <code className="min-w-0 flex-1 truncate rounded bg-panel-3 px-1.5 py-0.5 font-mono text-[11px] text-fg">{command}</code>
            <button type="button" title="Copy command" onClick={() => { void navigator.clipboard?.writeText(command).then(onCopied, () => {}); }}
              className="flex h-6 shrink-0 items-center gap-1 rounded-md px-1.5 hover:bg-panel-3">{copied ? <Check size={11} /> : <Copy size={11} />}{copied ? 'Copied' : 'Copy'}</button>
          </div>
        </>
      ) : <div>Update {label} with its own installer, then reopen this list.</div>}
      <div className="mt-1 text-fg-subtle">ArchaDev never updates a CLI for you.</div>
    </div>
  );
}

/**
 * Effort steps: the width is split into n equal segments, each with its dot centred in it and its label
 * centred under the dot (labels may overflow their segment but never move a dot). A pointer press or drag
 * anywhere on the track selects the segment under it. Also a keyboard slider.
 */
export function EffortSlider({ label, levels, value, onChange }: { label: string; levels: string[]; value: string; onChange: (level: string) => void }) {
  const n = levels.length;
  const at = Math.max(0, levels.indexOf(value));
  const pick = (i: number) => { const l = levels[i]; if (l && l !== value) onChange(l); };
  const fromPointer = (e: React.PointerEvent<HTMLDivElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    pick(levelAtPointer(e.clientX, r.left, r.width, n));
  };
  const inset = `${50 / n}%`;
  return (
    <div role="slider" tabIndex={0} aria-label={`Effort for ${label}`} aria-valuemin={0} aria-valuemax={n - 1} aria-valuenow={at} aria-valuetext={effortLabel(value)}
      onKeyDown={(e) => {
        const next = sliderKey(e.key, at, n);
        if (next === null) return;
        e.preventDefault(); e.stopPropagation(); pick(next);
      }}
      onPointerDown={(e) => { e.currentTarget.setPointerCapture(e.pointerId); fromPointer(e); }}
      onPointerMove={(e) => { if (e.currentTarget.hasPointerCapture(e.pointerId)) fromPointer(e); }}
      className="relative w-full cursor-pointer touch-none select-none rounded-md outline-none focus-visible:ring-2 focus-visible:ring-accent">
      {/* Track between the first and last dot, and the part filled up to the selected one. */}
      <div className="pointer-events-none absolute top-[6px] h-px bg-line" style={{ left: inset, right: inset }}>
        <div className="h-px bg-accent" style={{ width: `${fillShare(at, n) * 100}%` }} />
      </div>
      <div className="grid" style={{ gridTemplateColumns: `repeat(${n}, minmax(0, 1fr))` }}>
        {levels.map((l, i) => (
          <div key={l} data-level={l} className="pointer-events-none flex min-w-0 flex-col items-center">
            <span className={cn('h-3 w-3 rounded-full ring-2 transition-colors', i === at ? 'bg-accent ring-accent/40' : i < at ? 'bg-accent ring-transparent' : 'bg-panel-3 ring-line')} />
            <span className={cn('mt-1 whitespace-nowrap text-center text-[10px] text-fg-subtle', i === at && 'font-medium text-fg')}>{effortLabel(l)}</span>
          </div>
        ))}
      </div>
    </div>
  );
}

export function FastToggle({ on, onToggle }: { on: boolean; onToggle: () => void }) {
  return (
    <button type="button" aria-pressed={on} title={FAST_NOTE} onClick={onToggle}
      className={cn('flex h-7 shrink-0 items-center gap-1 rounded-lg px-2 text-[11px] ring-1 transition-colors', on ? 'bg-accent-soft text-fg ring-accent/50' : 'text-fg-muted ring-line hover:bg-panel-3')}>
      <Zap size={11} />Fast
    </button>
  );
}
