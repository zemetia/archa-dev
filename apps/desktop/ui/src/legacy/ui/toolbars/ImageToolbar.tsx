import { FlipHorizontal2, FlipVertical2, ImageUp } from 'lucide-react';
import type { ImageNode } from '@archa/schema';
import { commitPatch, previewPatch } from '../../lib/livePatch';
import { imageSrcFromFile } from '../../lib/importers';
import { toast } from '../../lib/store';
import { Slider } from '../TextEffectsPanel';
import { Bar, Divider, Pop, Toggle } from './parts';
import { Border, Effects, Radius, Transparency } from './common';
import { LayerActions } from './LayerActions';

const NEUTRAL = { brightness: 1, contrast: 1, saturation: 1, grayscale: 0, blur: 0 };
const FULL = { x: 0, y: 0, width: 1, height: 1 };

/** Picture tools: replace, crop, flip, adjust, rounding, border, transparency, effects, layer actions. */
export function ImageToolbar({ n }: { n: ImageNode }) {
  const filters = { ...NEUTRAL, ...n.filters };
  const crop = n.crop ?? FULL;
  const adjusted = JSON.stringify(filters) !== JSON.stringify(NEUTRAL);
  const replace = () => {
    const input = document.createElement('input');
    input.type = 'file';
    input.accept = 'image/png,image/jpeg,image/webp,image/gif,image/svg+xml,.svg';
    input.onchange = async () => {
      const file = input.files?.[0];
      if (!file) return;
      try { commitPatch(n.id, { src: await imageSrcFromFile(file), crop: null }, 'Replace image'); }
      catch (e) { toast(`Replace failed: ${(e as Error).message}`, 'error'); }
    };
    input.click();
  };
  // Crop edges in % of the source: left, top, right, bottom.
  const edges = { left: crop.x, top: crop.y, right: 1 - crop.x - crop.width, bottom: 1 - crop.y - crop.height };
  const cropWith = (side: keyof typeof edges, pct: number) => {
    const e = { ...edges, [side]: pct / 100 };
    const width = Math.max(0.05, 1 - e.left - e.right), height = Math.max(0.05, 1 - e.top - e.bottom);
    const next = { x: Math.min(e.left, 1 - width), y: Math.min(e.top, 1 - height), width, height };
    return next.x === 0 && next.y === 0 && next.width === 1 && next.height === 1 ? null : next;
  };
  const filter = (key: keyof typeof NEUTRAL, label: string, min: number, max: number, step: number) => (
    <Slider key={key} label={label} value={filters[key]} min={min} max={max} step={step}
      onPreview={(v) => previewPatch(n.id, { filters: { ...filters, [key]: v } })} onCommit={(v) => commitPatch(n.id, { filters: { ...filters, [key]: v } }, label)} />
  );
  return (
    <Bar>
      <Toggle title="Replace image" onClick={replace}><ImageUp size={16} /></Toggle>
      <Divider />
      <Pop title="Crop" trigger={<span className={n.crop ? 'text-[13px] font-medium text-accent-fg' : 'text-[13px] font-medium text-fg'}>Crop</span>}>
        <div className="w-60 space-y-3">
          {(['left', 'top', 'right', 'bottom'] as const).map((side) => (
            <Slider key={side} label={side[0]!.toUpperCase() + side.slice(1)} value={Math.round(edges[side] * 100)} min={0} max={90}
              onPreview={(v) => previewPatch(n.id, { crop: cropWith(side, v) })} onCommit={(v) => commitPatch(n.id, { crop: cropWith(side, v) }, 'Crop image')} />
          ))}
          <ResetButton disabled={!n.crop} onClick={() => commitPatch(n.id, { crop: null }, 'Reset crop')} />
        </div>
      </Pop>
      <Toggle title="Flip horizontal" active={n.flipX} onClick={() => commitPatch(n.id, { flipX: !n.flipX }, 'Flip image')}><FlipHorizontal2 size={16} /></Toggle>
      <Toggle title="Flip vertical" active={n.flipY} onClick={() => commitPatch(n.id, { flipY: !n.flipY }, 'Flip image')}><FlipVertical2 size={16} /></Toggle>
      <Pop title="Adjust" trigger={<span className={adjusted ? 'text-[13px] font-medium text-accent-fg' : 'text-[13px] font-medium text-fg'}>Adjust</span>}>
        <div className="w-60 space-y-3">
          {filter('brightness', 'Brightness', 0, 2, 0.05)}
          {filter('contrast', 'Contrast', 0, 2, 0.05)}
          {filter('saturation', 'Saturation', 0, 2, 0.05)}
          {filter('grayscale', 'Black & white', 0, 1, 0.05)}
          {filter('blur', 'Blur', 0, 40, 0.5)}
          <ResetButton disabled={!adjusted} onClick={() => commitPatch(n.id, { filters: NEUTRAL }, 'Reset adjustments')} />
        </div>
      </Pop>
      <Divider />
      <Radius n={n} />
      <Border n={n} />
      <Transparency n={n} />
      <Effects n={n} />
      <Divider />
      <LayerActions />
    </Bar>
  );
}

function ResetButton({ disabled, onClick }: { disabled: boolean; onClick: () => void }) {
  return (
    <button disabled={disabled} onClick={onClick} className="h-7 w-full rounded-lg bg-panel-3 text-[12px] text-fg hover:brightness-110 disabled:opacity-40">Reset</button>
  );
}
