import { useEffect, useRef, useState, type ReactNode } from 'react';
import { cn } from '../controls';

/* Building blocks shared by the contextual toolbars (TextToolbar, ImageToolbar, ShapeToolbar, EmbedToolbar). */

export const Divider = () => <span className="mx-0.5 h-6 w-px bg-line" />;

export function Toggle({ title, active, onClick, children }: { title: string; active?: boolean; onClick: () => void; children: ReactNode }) {
  return (
    <button title={title} aria-label={title} aria-pressed={active} onClick={onClick}
      className={cn('flex h-8 w-8 items-center justify-center rounded-lg transition-colors', active ? 'bg-accent-soft text-accent-fg' : 'text-fg hover:bg-panel-3')}>
      {children}
    </button>
  );
}

/** Toolbar button with a small panel below it; closes on an outside click or Escape. */
export function Pop({ title, trigger, children }: { title: string; trigger: ReactNode; children: ReactNode }) {
  const [open, setOpen] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const close = (e: PointerEvent) => { if (!root.current?.contains(e.target as globalThis.Node)) setOpen(false); };
    const esc = (e: KeyboardEvent) => { if (e.key === 'Escape') setOpen(false); };
    window.addEventListener('pointerdown', close, true);
    window.addEventListener('keydown', esc);
    return () => { window.removeEventListener('pointerdown', close, true); window.removeEventListener('keydown', esc); };
  }, [open]);
  return (
    <div ref={root} className="relative">
      <button title={title} aria-label={title} aria-expanded={open} onClick={() => setOpen((o) => !o)}
        className={cn('flex h-8 w-8 items-center justify-center rounded-lg transition-colors', open ? 'bg-panel-3' : 'hover:bg-panel-3')}>{trigger}</button>
      {open && <div className="absolute left-1/2 top-10 z-40 -translate-x-1/2 rounded-xl border border-line bg-panel p-3 shadow-xl shadow-black/40">{children}</div>}
    </div>
  );
}

export function CheckerIcon() {
  return (
    <svg viewBox="0 0 16 16" className="h-4 w-4" aria-hidden>
      <rect x="1" y="1" width="14" height="14" rx="2" className="fill-none stroke-fg" strokeWidth="1.2" />
      {[0, 1, 2, 3].flatMap((r) => [0, 1, 2, 3].filter((c) => (r + c) % 2 === 0).map((c) => <rect key={`${r}${c}`} x={1.5 + c * 3.25} y={1.5 + r * 3.25} width="3.25" height="3.25" className="fill-fg" />))}
    </svg>
  );
}

/** The floating bar itself (same look as the text toolbar). */
export function Bar({ children }: { children: ReactNode }) {
  return (
    <div className="pointer-events-auto flex h-11 items-center gap-1 rounded-xl border border-line bg-panel px-1.5 shadow-xl shadow-black/30" onPointerDown={(e) => e.stopPropagation()}>
      {children}
    </div>
  );
}

/** Text button in the bar (Effects, Crop, …); `active` marks a setting that is on. */
export function TextButton({ title, active, onClick, children }: { title: string; active?: boolean; onClick: () => void; children: ReactNode }) {
  return (
    <button title={title} aria-pressed={active} onClick={onClick}
      className={cn('flex h-8 items-center gap-1.5 rounded-lg px-2.5 text-[13px] font-medium transition-colors', active ? 'bg-accent-soft text-accent-fg' : 'text-fg hover:bg-panel-3')}>
      {children}
    </button>
  );
}

/** Small number field with a label, committing on blur / Enter. */
export function NumberInput({ label, value, min = 0, max = 10000, onCommit }: { label: string; value: number; min?: number; max?: number; onCommit: (v: number) => void }) {
  const [text, setText] = useState(String(value));
  useEffect(() => setText(String(Math.round(value * 10) / 10)), [value]);
  const done = () => { const v = Number(text); if (Number.isFinite(v) && v !== value) onCommit(Math.min(max, Math.max(min, v))); else setText(String(value)); };
  return (
    <label className="flex items-center justify-between gap-2 text-[12px]">
      <span className="text-fg-muted">{label}</span>
      <input value={text} aria-label={label} onChange={(e) => setText(e.target.value)} onBlur={done} onFocus={(e) => e.target.select()}
        onKeyDown={(e) => { e.stopPropagation(); if (e.key === 'Enter') (e.target as HTMLInputElement).blur(); }}
        className="h-6 w-16 rounded-md bg-panel-3 px-1.5 text-right text-[12px] text-fg" />
    </label>
  );
}

/** Segmented choice (Solid / Dashed / Dotted, Row / Column, …). */
export function Segments<T extends string>({ value, options, onChange }: { value: T; options: Array<{ value: T; label: ReactNode; title?: string }>; onChange: (v: T) => void }) {
  return (
    <div className="flex rounded-lg bg-panel-3 p-0.5">
      {options.map((o) => (
        <button key={o.value} title={o.title} onClick={() => onChange(o.value)}
          className={cn('flex h-7 flex-1 items-center justify-center rounded-md px-2 text-[12px]', o.value === value ? 'bg-panel text-fg shadow' : 'text-fg-muted hover:text-fg')}>{o.label}</button>
      ))}
    </div>
  );
}

export function useOutsideClose(open: boolean, close: () => void) {
  const root = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const h = (e: PointerEvent) => { if (!root.current?.contains(e.target as globalThis.Node)) close(); };
    window.addEventListener('pointerdown', h, true);
    return () => window.removeEventListener('pointerdown', h, true);
  }, [open, close]);
  return root;
}
