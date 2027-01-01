import { ChevronDown, ChevronUp } from 'lucide-react';
import { useState } from 'react';
import {
  formatBytes,
  formatDate,
  formatDimensions,
  formatDuration,
  kindLabel,
  originLabel,
} from '../logic/format';
import type { AssetEntry } from '../types';
import { fileName } from './assetIcons';
import { PreviewSwitch } from './PreviewSwitch';

export interface DetailsPaneProps {
  entry: AssetEntry;
  onUse?: (entry: AssetEntry) => void;
}

function MetaRow({ label, value }: { label: string; value: string }) {
  return (
    <div className="grid grid-cols-[72px_1fr] gap-2 text-[11px]">
      <dt className="text-fg-muted">{label}</dt>
      <dd className="truncate font-mono text-[10px] text-fg" title={value}>
        {value}
      </dd>
    </div>
  );
}

export function DetailsPane({ entry, onUse }: DetailsPaneProps) {
  const [open, setOpen] = useState(true);
  const dimensions = formatDimensions(entry.width ?? undefined, entry.height ?? undefined);
  const duration = entry.duration != null ? formatDuration(entry.duration) : null;

  return (
    <section
      aria-label="Asset details"
      className="flex shrink-0 flex-col border-t border-line bg-panel"
    >
      <div className="flex h-8 items-center justify-between gap-2 px-2.5">
        <button
          type="button"
          aria-expanded={open}
          onClick={() => setOpen((prev) => !prev)}
          className="flex min-w-0 flex-1 items-center gap-1.5 text-left text-[11px] font-semibold text-fg focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-accent"
        >
          {open ? (
            <ChevronDown className="h-3.5 w-3.5 shrink-0 text-fg-muted" aria-hidden="true" />
          ) : (
            <ChevronUp className="h-3.5 w-3.5 shrink-0 text-fg-muted" aria-hidden="true" />
          )}
          <span className="truncate">{fileName(entry.path)}</span>
        </button>
        {onUse && entry.kind === 'image' && (
          <button
            type="button"
            onClick={() => onUse(entry)}
            className="h-6 shrink-0 rounded-md bg-accent px-2.5 text-[10px] font-medium text-white transition-opacity hover:opacity-90"
          >
            Use in scene
          </button>
        )}
      </div>
      {open && (
        <div className="grid max-h-72 grid-cols-1 gap-3 overflow-y-auto border-t border-line p-2.5">
          <PreviewSwitch entry={entry} />
          <dl className="flex flex-col gap-1">
            <MetaRow label="Path" value={entry.path} />
            <MetaRow label="Kind" value={kindLabel(entry.kind)} />
            <MetaRow label="Origin" value={originLabel(entry.origin)} />
            <MetaRow label="Size" value={formatBytes(entry.size)} />
            {dimensions && <MetaRow label="Dimensions" value={dimensions} />}
            {duration && <MetaRow label="Duration" value={duration} />}
            <MetaRow label="Added" value={formatDate(entry.addedAt)} />
            {entry.source && <MetaRow label="Source" value={entry.source} />}
            <MetaRow label="SHA-256" value={entry.sha256.slice(0, 12)} />
          </dl>
        </div>
      )}
    </section>
  );
}
