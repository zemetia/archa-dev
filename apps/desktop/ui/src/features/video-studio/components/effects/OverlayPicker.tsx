import type { Clip, VideoSpec } from '@archa/bindings';
import { ImagePlus, X } from 'lucide-react';
import { useEffect, useState } from 'react';
import { type AssetEntry, queryAssets } from '../engineBridge';
import { placeOverlayClip } from './overlayPlace';

function assetFileName(path: string): string {
  const parts = path.split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

export interface OverlayPickerProps {
  clip: Clip;
  onUpdateSpec: (fn: (spec: VideoSpec) => VideoSpec, opts?: { coalesceKey?: string }) => void;
}

export function OverlayPicker({ clip, onUpdateSpec }: OverlayPickerProps) {
  const [open, setOpen] = useState(false);
  const [entries, setEntries] = useState<AssetEntry[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    let active = true;
    setLoading(true);
    setError(null);
    queryAssets({
      folder: '',
      recursive: true,
      text: '',
      filter: { kinds: ['image', 'svg'], origin: null },
      sort: 'nameAsc',
    })
      .then((rows) => {
        if (active) setEntries(rows);
      })
      .catch((err: unknown) => {
        if (active) setError(err instanceof Error ? err.message : 'Failed to load assets');
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
    };
  }, [open]);

  const handlePick = (entry: AssetEntry) => {
    const kind = entry.kind === 'svg' ? 'svg' : 'image';
    const name = assetFileName(entry.path);
    onUpdateSpec((spec) => placeOverlayClip(spec, clip, { path: entry.path, kind, name }).spec);
    setOpen(false);
  };

  return (
    <div className="flex flex-col gap-2">
      <button
        type="button"
        title="Add an image or SVG overlay on a track above this clip (or drag from Assets tab)"
        onClick={() => setOpen((v) => !v)}
        className="flex h-7 items-center justify-center gap-1.5 rounded-lg border border-line bg-panel-2 px-2 text-[11px] font-medium text-fg transition-colors hover:bg-panel-3"
      >
        <ImagePlus className="h-3.5 w-3.5" />
        <span>Add overlay</span>
      </button>

      {open && (
        <div className="flex flex-col gap-1.5 rounded-lg border border-line bg-panel-2 p-2">
          <div className="flex items-center justify-between text-[10px] text-fg-muted">
            <span>Select image / SVG</span>
            <button
              type="button"
              aria-label="Close overlay picker"
              onClick={() => setOpen(false)}
              className="rounded p-0.5 hover:bg-panel-3 hover:text-fg"
            >
              <X className="h-3 w-3" />
            </button>
          </div>
          {loading && <div className="py-1 text-[10px] text-fg-subtle">Loading assets…</div>}
          {error && <div className="py-1 text-[10px] text-fg-muted">{error}</div>}
          {!loading && !error && entries.length === 0 && (
            <div className="py-1 text-[10px] text-fg-subtle">
              No image or SVG assets in library.
            </div>
          )}
          {!loading && !error && entries.length > 0 && (
            <div className="flex max-h-36 flex-col gap-1 overflow-y-auto">
              {entries.map((entry) => (
                <button
                  key={entry.path}
                  type="button"
                  onClick={() => handlePick(entry)}
                  className="flex items-center justify-between gap-2 rounded px-2 py-1 text-left text-[11px] text-fg transition-colors hover:bg-panel-3"
                >
                  <span className="truncate">{assetFileName(entry.path)}</span>
                  <span className="shrink-0 text-[9px] uppercase text-fg-subtle">{entry.kind}</span>
                </button>
              ))}
            </div>
          )}
        </div>
      )}
    </div>
  );
}
