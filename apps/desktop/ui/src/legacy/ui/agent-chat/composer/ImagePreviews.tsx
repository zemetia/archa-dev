import { useEffect, useState } from 'react';
import { X } from 'lucide-react';
import type { ImagePreview } from './inline-editor-logic';

/**
 * Thumbnails of the pasted images, above the input. Each one matches an `[Image #n]` badge in the
 * text: removing a thumbnail removes its badge (and the other way round). Click opens a larger view.
 */
export function ImagePreviews({
  items,
  onRemove,
}: {
  items: ImagePreview[];
  onRemove: (id: string) => void;
}) {
  const [open, setOpen] = useState<string | null>(null);
  const shown = items.find((p) => p.id === open);

  useEffect(() => {
    if (!shown) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setOpen(null);
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [shown]);

  if (!items.length) return null;
  return (
    <>
      <div className="flex flex-wrap gap-1.5 px-1 pb-1.5" data-testid="image-previews">
        {items.map((p) => (
          <div key={p.id} className="group relative h-14 w-14 shrink-0">
            <button
              type="button"
              title={`Image #${p.n} — click to enlarge`}
              onClick={() => setOpen(p.id)}
              className="h-full w-full overflow-hidden rounded-lg border border-line bg-panel-2 hover:border-accent/60"
            >
              <img src={p.thumb} alt={`Image #${p.n}`} className="h-full w-full object-cover" />
            </button>
            <span className="pointer-events-none absolute bottom-0.5 left-0.5 rounded bg-black/60 px-1 text-[9px] font-medium leading-3 text-white">
              #{p.n}
            </span>
            <button
              type="button"
              title={`Remove Image #${p.n}`}
              onClick={() => onRemove(p.id)}
              className="absolute -right-1 -top-1 flex h-4 w-4 items-center justify-center rounded-full bg-panel-3 text-fg-muted opacity-0 shadow ring-1 ring-line hover:text-fg group-hover:opacity-100 focus:opacity-100"
            >
              <X size={9} />
            </button>
          </div>
        ))}
      </div>
      {shown && (
        <div
          role="dialog"
          aria-label={`Image #${shown.n}`}
          onClick={() => setOpen(null)}
          className="fixed inset-0 z-[100] flex items-center justify-center bg-black/70 p-8"
        >
          <img
            src={shown.full}
            alt={`Image #${shown.n}`}
            onClick={(e) => e.stopPropagation()}
            className="max-h-full max-w-full rounded-lg object-contain shadow-2xl"
          />
        </div>
      )}
    </>
  );
}
