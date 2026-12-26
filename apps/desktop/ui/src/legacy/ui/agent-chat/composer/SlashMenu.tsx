import { Sparkles } from 'lucide-react';
import { cn } from '../../controls';

export interface SlashOption {
  name: string;
  description: string;
  source: string;
}

export function SlashMenu({
  options,
  activeIndex,
  onHover,
  onPick,
}: {
  options: readonly SlashOption[];
  activeIndex: number;
  onHover: (index: number) => void;
  onPick: (name: string) => void;
}) {
  if (options.length === 0) return null;
  return (
    <div
      role="listbox"
      className="absolute bottom-full left-0 right-0 z-20 mb-1.5 max-h-80 overflow-y-auto rounded-xl border border-line bg-panel-2 p-1 shadow-2xl shadow-black/40"
    >
      <div className="px-2 pb-1 pt-0.5 text-[10px] font-semibold uppercase tracking-wide text-fg-subtle">
        Skills · goes with this message
      </div>
      {options.map((o, i) => (
        <button
          key={o.name}
          type="button"
          role="option"
          aria-selected={i === activeIndex}
          onMouseEnter={() => onHover(i)}
          ref={i === activeIndex ? (el) => { el?.scrollIntoView({ block: 'nearest' }); } : undefined}
          onMouseDown={(e) => {
            e.preventDefault();
            onPick(o.name);
          }}
          className={cn('flex w-full items-start gap-2 rounded-lg px-2 py-1.5 text-left', i === activeIndex && 'bg-panel-3')}
        >
          <Sparkles size={12} className="mt-0.5 shrink-0 text-accent-fg" />
          <span className="min-w-0 flex-1">
            <span className="flex items-center gap-1.5 text-[12px] text-fg">
              /{o.name}
              <span className="text-[10px] text-fg-subtle">{o.source}</span>
            </span>
            <span className="block truncate text-[11px] text-fg-subtle">{o.description}</span>
          </span>
        </button>
      ))}
    </div>
  );
}
