import { useEffect, useId, useRef, useState, type KeyboardEvent, type ReactNode } from 'react';
import { Check, ChevronDown, Loader2 } from 'lucide-react';
import { cn } from './controls';

/*
 * Themed replacement for <select> (native popups ignore the app's tokens on Windows). Two triggers:
 * `ghost` (chat composer, the default) and `field` (inspector controls: same height, radius and fill as
 * the other fields). The menu opens up, down, or `auto` (down unless there is no room), at the
 * trigger's width or a fixed one. Keyboard: Enter / Space / ↓ opens, arrows move, Enter picks, Escape
 * closes and returns focus, a letter jumps to the next option starting with it.
 */

export type DropdownOption<T extends string> = {
  value: T;
  label: string;
  description?: string;
  /** Short muted hint at the right of the label, e.g. "Lossless, transparency". */
  hint?: string;
  /** Leading element, e.g. an agent colour dot. */
  icon?: ReactNode;
  /** Trailing note such as "Not installed". */
  note?: string;
  disabled?: boolean;
};

const ROW = 32;

export function Dropdown<T extends string>({ value, options, onChange, title, header, loading, placement = 'up', className, menuWidth = 240, footer, variant = 'ghost' }: {
  value: T;
  options: Array<DropdownOption<T>>;
  onChange: (v: T) => void;
  title?: string;
  header?: string;
  loading?: boolean;
  placement?: 'up' | 'down' | 'auto';
  className?: string;
  menuWidth?: number | 'trigger';
  footer?: ReactNode;
  variant?: 'ghost' | 'field';
}) {
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(0);
  const [up, setUp] = useState(placement === 'up');
  const root = useRef<HTMLDivElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const id = useId();
  const current = options.find((o) => o.value === value);

  useEffect(() => {
    if (!open) return;
    const close = (e: PointerEvent) => { if (!root.current?.contains(e.target as Node)) setOpen(false); };
    window.addEventListener('pointerdown', close, true);
    return () => { window.removeEventListener('pointerdown', close, true); };
  }, [open]);

  useEffect(() => {
    if (!open) return;
    setActive(Math.max(0, options.findIndex((o) => o.value === value)));
    list.current?.focus();
  }, [open, options, value]);

  const show = () => {
    if (placement === 'auto') {
      const r = trigger.current?.getBoundingClientRect();
      const need = Math.min(320, options.length * ROW + 16);
      setUp(!!r && window.innerHeight - r.bottom < need && r.top > window.innerHeight - r.bottom);
    } else setUp(placement === 'up');
    setOpen(true);
  };
  const hide = () => { setOpen(false); trigger.current?.focus(); };

  const pick = (o: DropdownOption<T> | undefined) => {
    if (!o || o.disabled) return;
    onChange(o.value);
    hide();
  };

  const step = (dir: 1 | -1) => {
    let i = active;
    for (let n = 0; n < options.length; n++) {
      i = (i + dir + options.length) % options.length;
      if (!options[i]?.disabled) break;
    }
    setActive(i);
  };

  /** Type-ahead: the next enabled option whose label starts with the letter, after the active one. */
  const jump = (ch: string) => {
    const k = ch.toLowerCase();
    for (let n = 1; n <= options.length; n++) {
      const i = (active + n) % options.length;
      if (!options[i]?.disabled && options[i]!.label.toLowerCase().startsWith(k)) { setActive(i); return; }
    }
  };

  const onListKey = (e: KeyboardEvent) => {
    e.stopPropagation();
    if (e.key === 'Escape' || e.key === 'Tab') { e.preventDefault(); hide(); }
    else if (e.key === 'ArrowDown') { e.preventDefault(); step(1); }
    else if (e.key === 'ArrowUp') { e.preventDefault(); step(-1); }
    else if (e.key === 'Home') { e.preventDefault(); setActive(0); }
    else if (e.key === 'End') { e.preventDefault(); setActive(options.length - 1); }
    else if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); pick(options[active]); }
    else if (e.key.length === 1 && /\S/.test(e.key)) jump(e.key);
  };

  const field = variant === 'field';
  return (
    <div ref={root} className={cn('relative min-w-0', className)}>
      <button ref={trigger} type="button" title={title} aria-label={title} aria-haspopup="listbox" aria-expanded={open} aria-controls={open ? `${id}-list` : undefined}
        onClick={() => (open ? hide() : show())}
        onKeyDown={(e) => { if (!open && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) { e.preventDefault(); e.stopPropagation(); show(); } }}
        className={cn('flex w-full min-w-0 items-center gap-1.5 outline-none transition-colors focus-visible:ring-2 focus-visible:ring-accent',
          field
            ? cn('h-8 rounded-lg bg-panel-2 px-2.5 text-[12px] text-fg ring-1 ring-line hover:bg-panel-3', open && 'bg-panel-3 ring-accent')
            : cn('h-7 rounded-md px-1.5 text-[11.5px] text-fg-muted hover:bg-panel-3 hover:text-fg', open && 'bg-panel-3 text-fg'))}>
        {current?.icon}
        <span className="min-w-0 flex-1 truncate text-left">{current?.label ?? 'Choose…'}</span>
        {loading ? <Loader2 size={11} className="shrink-0 animate-spin" />
          : <ChevronDown size={field ? 13 : 11} className={cn('shrink-0 text-fg-subtle transition-transform', open && 'rotate-180')} />}
      </button>
      {open && (
        <div ref={list} id={`${id}-list`} role="listbox" tabIndex={-1} aria-label={title} aria-activedescendant={`${id}-o${active}`}
          style={menuWidth === 'trigger' ? undefined : { width: menuWidth }} onKeyDown={onListKey}
          className={cn('absolute left-0 z-50 max-h-[320px] overflow-y-auto rounded-xl border border-line bg-panel-2 p-1 shadow-2xl shadow-black/50 outline-none',
            menuWidth === 'trigger' && 'right-0', up ? 'bottom-full mb-1.5' : 'top-full mt-1.5')}>
          {header && <div className="px-2 pb-1 pt-1.5 text-[10.5px] font-semibold uppercase tracking-wide text-fg-subtle">{header}</div>}
          {options.map((o, i) => (
            <button key={o.value || '__default'} id={`${id}-o${i}`} type="button" role="option" aria-selected={o.value === value} disabled={o.disabled} tabIndex={-1}
              onMouseEnter={() => setActive(i)} onClick={() => pick(o)}
              className={cn('flex w-full items-start gap-2 rounded-lg px-2 py-1.5 text-left',
                i === active && !o.disabled && 'bg-accent-soft', o.disabled && 'cursor-not-allowed opacity-45')}>
              {o.icon && <span className="mt-[3px] flex shrink-0">{o.icon}</span>}
              <span className="min-w-0 flex-1">
                <span className="flex items-center gap-1.5">
                  <span className={cn('truncate text-[12px]', o.hint && 'shrink-0', o.value === value || i === active ? 'font-medium text-fg' : 'text-fg-muted')}>{o.label}</span>
                  {o.note && <span className="shrink-0 rounded bg-panel px-1 py-px text-[9.5px] text-fg-subtle">{o.note}</span>}
                  {o.hint && <span className="ml-auto min-w-0 truncate pl-2 text-[10.5px] text-fg-subtle">{o.hint}</span>}
                </span>
                {o.description && <span className="block truncate text-[10.5px] text-fg-subtle">{o.description}</span>}
              </span>
              <Check size={12} className={cn('mt-[3px] shrink-0 text-accent-fg', o.value !== value && 'invisible')} />
            </button>
          ))}
          {footer && <div className="mt-1 border-t border-line pt-1">{footer}</div>}
        </div>
      )}
    </div>
  );
}
