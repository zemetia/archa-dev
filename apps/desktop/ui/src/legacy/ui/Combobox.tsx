import { useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent } from 'react';
import { createPortal } from 'react-dom';
import { Check, ChevronDown, Loader2 } from 'lucide-react';
import { cn } from './controls';

/*
 * Searchable single-select (WAI-ARIA combobox): one field that shows the chosen option's label and,
 * once focused, filters the list as you type. ↓ / ↑ move, Enter picks, Escape closes and keeps the
 * value, Tab closes. The menu is portalled with fixed position so scrolling panels never clip it; it
 * opens down unless there is no room. Same look as Dropdown's `field` trigger (design tokens only).
 */

export type ComboboxOption = { value: string; label: string; description?: string; hint?: string };

const MENU_HEIGHT = 320;
const MAX_ROWS = 300;

export function Combobox({ value, options, onChange, placeholder = 'Choose…', loading, disabled, ariaLabel, emptyText = 'No matches' }: {
  value: string | null;
  options: ComboboxOption[];
  onChange: (value: string) => void;
  placeholder?: string;
  loading?: boolean;
  disabled?: boolean;
  ariaLabel: string;
  emptyText?: string;
}) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState('');
  const [active, setActive] = useState(0);
  const [pos, setPos] = useState<{ left: number; top: number; width: number; up: boolean } | null>(null);
  const input = useRef<HTMLInputElement>(null);
  const menu = useRef<HTMLDivElement>(null);
  const id = useId();
  const current = options.find((o) => o.value === value);

  const matches = useMemo(() => {
    const q = query.trim().toLowerCase();
    const all = q ? options.filter((o) => o.label.toLowerCase().includes(q) || o.value.toLowerCase().includes(q) || o.description?.toLowerCase().includes(q)) : options;
    return { rows: all.slice(0, MAX_ROWS), more: Math.max(0, all.length - MAX_ROWS) };
  }, [options, query]);

  const show = () => {
    if (disabled || open) return;
    setQuery('');
    setOpen(true);
  };
  const close = () => { setOpen(false); setQuery(''); };
  const pick = (o: ComboboxOption | undefined) => {
    if (!o) return;
    close();
    if (o.value !== value) onChange(o.value);
  };

  useLayoutEffect(() => {
    if (!open) return;
    const place = () => {
      const r = input.current!.getBoundingClientRect();
      const up = window.innerHeight - r.bottom < MENU_HEIGHT + 8 && r.top > window.innerHeight - r.bottom;
      setPos({ left: r.left, top: up ? r.top - 4 : r.bottom + 4, width: Math.max(r.width, 260), up });
    };
    place();
    window.addEventListener('resize', place);
    return () => window.removeEventListener('resize', place);
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const outside = (e: PointerEvent) => {
      const t = e.target as Node;
      if (!menu.current?.contains(t) && !input.current?.contains(t)) close();
    };
    const onScroll = (e: Event) => { if (!menu.current?.contains(e.target as Node)) close(); };
    window.addEventListener('pointerdown', outside, true);
    window.addEventListener('scroll', onScroll, true);
    return () => { window.removeEventListener('pointerdown', outside, true); window.removeEventListener('scroll', onScroll, true); };
  }, [open]);

  // Start on the chosen option, then on the first match while filtering.
  useEffect(() => {
    if (!open) return;
    setActive(query ? 0 : Math.max(0, matches.rows.findIndex((o) => o.value === value)));
  }, [open, query, matches, value]);

  useEffect(() => {
    menu.current?.querySelector<HTMLElement>(`[data-index="${active}"]`)?.scrollIntoView({ block: 'nearest' });
  }, [active, open, pos]);

  const onKey = (e: KeyboardEvent<HTMLInputElement>) => {
    e.stopPropagation();
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      if (!open) { show(); return; }
      const n = matches.rows.length;
      if (n) setActive((i) => (i + (e.key === 'ArrowDown' ? 1 : -1) + n) % n);
    } else if (e.key === 'Enter') {
      e.preventDefault();
      if (open) pick(matches.rows[active]); else show();
    } else if (e.key === 'Escape') {
      if (open) { e.preventDefault(); close(); }
    } else if (e.key === 'Tab') close();
  };

  return (
    <div className="relative min-w-0 flex-1">
      <input ref={input} role="combobox" aria-label={ariaLabel} aria-expanded={open} aria-controls={open ? `${id}-list` : undefined} aria-autocomplete="list"
        aria-activedescendant={open && matches.rows.length ? `${id}-o${active}` : undefined} spellCheck={false} autoComplete="off" disabled={disabled}
        value={open ? query : current?.label ?? (value ?? '')} placeholder={open ? current?.label ?? placeholder : placeholder}
        onChange={(e) => { setQuery(e.target.value); if (!open) setOpen(true); }}
        onFocus={show} onClick={show} onKeyDown={onKey}
        className={cn('h-8 w-full min-w-0 truncate rounded-lg bg-panel-2 pl-2.5 pr-8 text-[12px] text-fg ring-1 ring-line placeholder:text-fg-subtle hover:bg-panel-3 focus:outline-none disabled:opacity-50',
          open && 'bg-panel-3 ring-accent')} />
      <span className="pointer-events-none absolute right-2.5 top-1/2 -translate-y-1/2 text-fg-subtle">
        {loading ? <Loader2 size={13} className="animate-spin" /> : <ChevronDown size={13} className={cn('transition-transform', open && 'rotate-180')} />}
      </span>
      {open && pos && createPortal(
        <div ref={menu} id={`${id}-list`} role="listbox" aria-label={ariaLabel}
          style={{ left: pos.left, top: pos.top, width: pos.width, maxHeight: MENU_HEIGHT, transform: pos.up ? 'translateY(-100%)' : undefined }}
          className="no-drag fixed z-[60] overflow-y-auto rounded-xl border border-line bg-panel-2 p-1 shadow-2xl shadow-black/50">
          {!matches.rows.length && <div className="px-2 py-2 text-[11.5px] text-fg-subtle">{loading ? 'Loading…' : emptyText}</div>}
          {matches.rows.map((o, i) => (
            <div key={o.value} id={`${id}-o${i}`} data-index={i} role="option" aria-selected={o.value === value}
              onMouseEnter={() => setActive(i)} onMouseDown={(e) => e.preventDefault()} onClick={() => pick(o)}
              className={cn('flex cursor-default items-start gap-2 rounded-lg px-2 py-1.5', i === active && 'bg-accent-soft')}>
              <span className="min-w-0 flex-1">
                <span className="flex items-center gap-1.5">
                  <span className={cn('truncate text-[12px]', o.value === value || i === active ? 'font-medium text-fg' : 'text-fg-muted')}>{o.label}</span>
                  {o.hint && <span className="ml-auto shrink-0 pl-2 text-[10.5px] text-fg-subtle">{o.hint}</span>}
                </span>
                {o.description && <span className="block truncate font-mono text-[10.5px] text-fg-subtle">{o.description}</span>}
              </span>
              <Check size={12} className={cn('mt-[3px] shrink-0 text-accent-fg', o.value !== value && 'invisible')} />
            </div>
          ))}
          {matches.more > 0 && <div className="px-2 py-1.5 text-[10.5px] text-fg-subtle">{matches.more} more — type to narrow the list</div>}
        </div>,
        document.body,
      )}
    </div>
  );
}
