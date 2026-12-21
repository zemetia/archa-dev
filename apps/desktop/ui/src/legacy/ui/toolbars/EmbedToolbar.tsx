import { useEffect, useState } from 'react';
import { MousePointerClick, RotateCw } from 'lucide-react';
import type { EmbedNode } from '@archa/schema';
import { commitPatch } from '../../lib/livePatch';
import { useStore } from '../../lib/store';
import { EMBED_DEVICES, reloadEmbed } from '../../canvas/EmbedLayer';
import { Bar, Divider, Toggle } from './parts';
import { Effects, Radius, Transparency } from './common';
import { LayerActions } from './LayerActions';
import { cn } from '../controls';

/** "example.com" → https, "localhost:3000" → http; anything with a scheme stays. */
export function normalizeUrl(raw: string): string {
  const v = raw.trim();
  if (!v || /^[a-z][a-z0-9+.-]*:/i.test(v)) return v;
  return /^localhost|^\d+\.\d+\.\d+\.\d+/.test(v) ? `http://${v}` : `https://${v}`;
}

/** Website frame tools: address, refresh, interact vs edit, device size, rounding, transparency, effects. */
export function EmbedToolbar({ n }: { n: EmbedNode }) {
  const interacting = useStore((s) => s.interactEmbed === n.id);
  const [url, setUrl] = useState(n.url);
  useEffect(() => setUrl(n.url), [n.url]);
  const go = () => { const u = normalizeUrl(url); if (u && u !== n.url) void commitPatch(n.id, { url: u }, 'Website address'); else setUrl(n.url); };
  return (
    <Bar>
      <input value={url} aria-label="Website address" placeholder="https://" spellCheck={false}
        onChange={(e) => setUrl(e.target.value)} onBlur={go} onFocus={(e) => e.target.select()}
        onKeyDown={(e) => { e.stopPropagation(); if (e.key === 'Enter') (e.target as HTMLInputElement).blur(); if (e.key === 'Escape') { setUrl(n.url); (e.target as HTMLInputElement).blur(); } }}
        className="h-8 w-64 rounded-lg bg-panel-3 px-2.5 font-mono text-[12px] text-fg ring-1 ring-transparent focus:ring-accent" />
      <Toggle title="Refresh" onClick={() => reloadEmbed(n.id)}><RotateCw size={15} /></Toggle>
      <button title={interacting ? 'Back to editing (Esc)' : 'Interact: click and type inside the page'}
        onClick={() => useStore.setState({ interactEmbed: interacting ? null : n.id })}
        className={cn('flex h-8 items-center gap-1.5 rounded-lg px-2.5 text-[13px] font-medium', interacting ? 'bg-accent-soft text-accent-fg' : 'text-fg hover:bg-panel-3')}>
        <MousePointerClick size={15} />{interacting ? 'Interacting' : 'Interact'}
      </button>
      <Divider />
      {EMBED_DEVICES.map(({ label, width, height, Icon }) => {
        const on = Math.round(n.width) === width && Math.round(n.height) === height;
        return (
          <Toggle key={label} title={`${label} ${width}×${height}`} active={on}
            onClick={() => void commitPatch(n.id, { width, height, sizing: { horizontal: 'fixed', vertical: 'fixed' } }, `${label} size`)}><Icon size={15} /></Toggle>
        );
      })}
      <Divider />
      <Radius n={n} />
      <Transparency n={n} />
      <Effects n={n} />
      <Divider />
      <LayerActions />
    </Bar>
  );
}
