import { Download } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { cn } from './cn';

export interface ExportOptions {
  format: 'mp4' | 'gif';
  shortSide: number;
}

export interface ExportMenuProps {
  disabled?: boolean;
  onExport: (options: ExportOptions) => void;
}

export function ExportMenu({ disabled, onExport }: ExportMenuProps) {
  const [open, setOpen] = useState(false);
  const [format, setFormat] = useState<'mp4' | 'gif'>('mp4');
  const [shortSide, setShortSide] = useState<number>(1080);
  const containerRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (event: MouseEvent) => {
      if (containerRef.current && !containerRef.current.contains(event.target as Node)) {
        setOpen(false);
      }
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') setOpen(false);
    };
    window.addEventListener('mousedown', onPointerDown);
    window.addEventListener('keydown', onKeyDown);
    return () => {
      window.removeEventListener('mousedown', onPointerDown);
      window.removeEventListener('keydown', onKeyDown);
    };
  }, [open]);

  return (
    <div ref={containerRef} className="relative">
      <button
        type="button"
        disabled={disabled}
        aria-expanded={open}
        aria-haspopup="dialog"
        aria-label="Export video"
        title="Export video"
        onClick={() => setOpen((prev) => !prev)}
        className="flex h-8 items-center gap-1.5 rounded-lg bg-accent px-3 text-[12px] font-medium text-white transition-opacity hover:opacity-90 disabled:pointer-events-none disabled:opacity-40"
      >
        <Download className="h-3.5 w-3.5" />
        <span>Export</span>
      </button>
      {open && (
        <div
          role="dialog"
          aria-label="Export settings"
          className="absolute right-0 top-10 z-50 w-56 rounded-xl border border-line bg-panel p-3 shadow-xl"
        >
          <div className="mb-3">
            <div className="mb-1.5 text-[11px] font-medium text-fg-muted">Format</div>
            <div className="grid grid-cols-2 gap-1 rounded-lg bg-panel-2 p-0.5">
              {(['mp4', 'gif'] as const).map((item) => (
                <button
                  key={item}
                  type="button"
                  aria-pressed={format === item}
                  onClick={() => setFormat(item)}
                  className={cn(
                    'rounded-md py-1 text-[11px] font-medium uppercase transition-colors',
                    format === item
                      ? 'bg-accent text-white'
                      : 'text-fg-muted hover:bg-panel-3 hover:text-fg',
                  )}
                >
                  {item}
                </button>
              ))}
            </div>
          </div>
          <div className="mb-3">
            <div className="mb-1.5 text-[11px] font-medium text-fg-muted">Height (short side)</div>
            <div className="grid grid-cols-2 gap-1 rounded-lg bg-panel-2 p-0.5">
              {[720, 1080].map((size) => (
                <button
                  key={size}
                  type="button"
                  aria-pressed={shortSide === size}
                  onClick={() => setShortSide(size)}
                  className={cn(
                    'rounded-md py-1 text-[11px] font-medium transition-colors',
                    shortSide === size
                      ? 'bg-accent text-white'
                      : 'text-fg-muted hover:bg-panel-3 hover:text-fg',
                  )}
                >
                  {size}p
                </button>
              ))}
            </div>
          </div>
          <button
            type="button"
            onClick={() => {
              setOpen(false);
              onExport({ format, shortSide });
            }}
            className="flex h-8 w-full items-center justify-center gap-1.5 rounded-lg bg-accent text-[12px] font-medium text-white transition-opacity hover:opacity-90"
          >
            <Download className="h-3.5 w-3.5" />
            <span>Export {format.toUpperCase()}</span>
          </button>
        </div>
      )}
    </div>
  );
}
