import { Square, SquareDashed } from 'lucide-react';
import { hexToColor, type Color, type Effect, type Stroke } from '@archa/schema';
import { commitPatch, previewPatch } from '../../lib/livePatch';
import { ColorField } from '../controls';
import { Slider } from '../TextEffectsPanel';
import { CheckerIcon, NumberInput, Pop, Segments } from './parts';

/*
 * Controls every element toolbar shares: transparency, corner radius, border, and Effects
 * (drop shadow + blur). Sliders preview on the view model and land as one undo step on release.
 */

type Styled = { id: string; opacity: number; effects?: Effect[]; strokes?: Stroke[]; cornerRadius?: number; width: number; height: number };

export function Transparency({ n }: { n: Styled }) {
  return (
    <Pop title="Transparency" trigger={<CheckerIcon />}>
      <div className="w-60">
        <Slider label="Transparency" value={Math.round((1 - n.opacity) * 100)} min={0} max={100}
          onPreview={(t) => previewPatch(n.id, { opacity: 1 - t / 100 })} onCommit={(t) => commitPatch(n.id, { opacity: 1 - t / 100 }, 'Transparency')} />
      </div>
    </Pop>
  );
}

export function Radius({ n }: { n: Styled & { cornerRadius: number } }) {
  const max = Math.round(Math.min(n.width, n.height) / 2);
  return (
    <Pop title="Corner rounding" trigger={<RadiusIcon />}>
      <div className="w-60">
        <Slider label="Corner rounding" value={Math.min(n.cornerRadius, max)} min={0} max={Math.max(1, max)}
          onPreview={(cornerRadius) => previewPatch(n.id, { cornerRadius })} onCommit={(cornerRadius) => commitPatch(n.id, { cornerRadius }, 'Corner rounding')} />
      </div>
    </Pop>
  );
}

const DASHES = [
  { value: 'none', label: 'None' },
  { value: 'solid', label: 'Solid' },
  { value: 'dashed', label: 'Dashed' },
  { value: 'dotted', label: 'Dotted' },
] as const;

/** First stroke as a Canva-style border: style, weight, colour. */
export function Border({ n }: { n: Styled & { strokes: Stroke[] } }) {
  const s = n.strokes.find((x) => x.visible);
  const base: Stroke = s ?? { color: hexToColor('#18181b'), width: 4, align: 'inside', dash: 'solid', visible: true };
  const write = (patch: Partial<Stroke> | null, label: string) => {
    const rest = n.strokes.filter((x) => x !== s);
    commitPatch(n.id, { strokes: patch ? [{ ...base, ...patch }, ...rest] : rest }, label);
  };
  const preview = (width: number) => previewPatch(n.id, { strokes: [{ ...base, width }, ...n.strokes.filter((x) => x !== s)] });
  return (
    <Pop title="Border" trigger={s ? <SquareDashed size={16} className="text-accent-fg" /> : <Square size={16} />}>
      <div className="w-64 space-y-3">
        <Segments value={s ? (s.dash ?? 'solid') : 'none'} options={DASHES.map((d) => ({ value: d.value, label: d.label }))}
          onChange={(v) => (v === 'none' ? write(null, 'Remove border') : write({ dash: v }, 'Border style'))} />
        {s && <>
          <Slider label="Border weight" value={s.width} min={0} max={40} step={0.5} onPreview={preview}
            onCommit={(width) => (width <= 0 ? write(null, 'Remove border') : write({ width }, 'Border weight'))} />
          <ColorField color={s.color} onCommit={(color: Color) => write({ color }, 'Border colour')} />
        </>}
      </div>
    </Pop>
  );
}

/** Effects: a drop shadow and a blur, each switched on with sensible defaults. */
export function Effects({ n }: { n: Styled & { effects: Effect[] } }) {
  const shadow = n.effects.find((e) => e.type === 'drop-shadow');
  const blur = n.effects.find((e) => e.type === 'layer-blur');
  const k = Math.max(1, Math.min(n.width, n.height) / 200);
  const replace = (type: Effect['type'], fx: Effect | null) => [...n.effects.filter((e) => e.type !== type), ...(fx ? [fx] : [])];
  const set = (type: Effect['type'], fx: Effect | null, label: string) => commitPatch(n.id, { effects: replace(type, fx) }, label);
  const live = (type: Effect['type'], fx: Effect) => previewPatch(n.id, { effects: replace(type, fx) });
  const sh = shadow?.type === 'drop-shadow' ? shadow : null;
  const bl = blur?.type === 'layer-blur' ? blur : null;
  const on = !!(sh?.visible || bl?.visible);
  return (
    <Pop title="Effects" trigger={<span className={on ? 'text-[13px] font-medium text-accent-fg' : 'text-[13px] font-medium text-fg'}>Effects</span>}>
      <div className="w-64 space-y-4">
        <div className="space-y-2">
          <Check label="Shadow" checked={!!sh?.visible}
            onChange={(v) => set('drop-shadow', v ? { type: 'drop-shadow', x: 0, y: Math.round(8 * k), blur: Math.round(24 * k), color: { ...hexToColor('#000000'), a: 0.3 }, visible: true } : null, v ? 'Add shadow' : 'Remove shadow')} />
          {sh?.visible && <>
            <Slider label="Blur" value={sh.blur} min={0} max={Math.round(200 * k)} onPreview={(b) => live('drop-shadow', { ...sh, blur: b })} onCommit={(b) => set('drop-shadow', { ...sh, blur: b }, 'Shadow blur')} />
            <Slider label="Distance" value={sh.y} min={-Math.round(100 * k)} max={Math.round(100 * k)} onPreview={(y) => live('drop-shadow', { ...sh, y })} onCommit={(y) => set('drop-shadow', { ...sh, y }, 'Shadow distance')} />
            <Slider label="Strength" value={Math.round(sh.color.a * 100)} min={0} max={100}
              onPreview={(a) => live('drop-shadow', { ...sh, color: { ...sh.color, a: a / 100 } })} onCommit={(a) => set('drop-shadow', { ...sh, color: { ...sh.color, a: a / 100 } }, 'Shadow strength')} />
            <ColorField color={{ ...sh.color, a: 1 }} onCommit={(c) => set('drop-shadow', { ...sh, color: { ...c, a: sh.color.a } }, 'Shadow colour')} />
          </>}
        </div>
        <div className="space-y-2 border-t border-line pt-3">
          <Check label="Blur" checked={!!bl?.visible} onChange={(v) => set('layer-blur', v ? { type: 'layer-blur', radius: Math.round(4 * k), visible: true } : null, v ? 'Add blur' : 'Remove blur')} />
          {bl?.visible && <Slider label="Amount" value={bl.radius} min={0} max={Math.round(50 * k)} onPreview={(radius) => live('layer-blur', { ...bl, radius })} onCommit={(radius) => set('layer-blur', { ...bl, radius }, 'Blur')} />}
        </div>
      </div>
    </Pop>
  );
}

function Check({ label, checked, onChange }: { label: string; checked: boolean; onChange: (v: boolean) => void }) {
  return (
    <label className="flex cursor-pointer items-center justify-between text-[12.5px] font-medium text-fg">
      {label}
      <input type="checkbox" checked={checked} onChange={(e) => onChange(e.target.checked)} className="h-4 w-4 accent-accent" />
    </label>
  );
}

export { NumberInput };

function RadiusIcon() {
  return (
    <svg viewBox="0 0 24 24" className="h-[17px] w-[17px] fill-none stroke-fg stroke-[1.8]" aria-hidden>
      <path d="M4 20V11a7 7 0 0 1 7-7h9" strokeLinecap="round" />
      <path d="M4 4h.01M20 20h.01M12 20h.01M20 12h.01" strokeLinecap="round" strokeWidth="2.6" />
    </svg>
  );
}
