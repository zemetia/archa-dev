import type { CSSProperties } from 'react';
import { LayoutGrid } from 'lucide-react';
import { colorToHex, hexToColor, paintColor, type EllipseNode, type FrameNode, type Paint, type PolygonNode, type RectNode, type StickyNode } from '@archa/schema';
import { commitPatch } from '../../lib/livePatch';
import { ColorField } from '../controls';
import { paintPreview } from '../inspector/StyleSections';
import { Bar, Divider, NumberInput, Pop, Segments } from './parts';
import { Border, Effects, Radius, Transparency } from './common';
import { LayerActions } from './LayerActions';

export type ShapeLike = FrameNode | RectNode | EllipseNode | PolygonNode | StickyNode;

const NO_FILL_SLASH = 'linear-gradient(135deg, transparent 45%, #ef4444 45%, #ef4444 55%, transparent 55%)';

/** Swatch CSS using only longhands so switching between filled and empty layers never mixes `background` with `backgroundImage`. */
export function shapeSwatchStyle(first: Paint | undefined): CSSProperties {
  if (!first) return { backgroundColor: 'transparent', backgroundImage: NO_FILL_SLASH };
  if (first.type === 'solid') return { backgroundColor: colorToHex(first.color, true), backgroundImage: 'none' };
  if (first.type === 'linear-gradient' || first.type === 'radial-gradient') {
    return { backgroundColor: 'transparent', backgroundImage: paintPreview(first) };
  }
  return { backgroundColor: 'var(--color-panel-3)', backgroundImage: 'none' };
}

/** Frame and shape tools: fill, border, rounding, transparency, effects, auto-layout spacing, layer actions. */
export function ShapeToolbar({ n }: { n: ShapeLike }) {
  const i = n.fills.findIndex((f) => f.visible);
  const first = i >= 0 ? n.fills[i]! : undefined;
  const color = (first && paintColor(first)) || hexToColor('#ffffff');
  const setFill = (c: typeof color) => {
    const fills = [...n.fills];
    const paint = { type: 'solid' as const, color: c, visible: true };
    if (i >= 0) fills[i] = paint; else fills.push(paint);
    return commitPatch(n.id, { fills }, n.type === 'frame' && !n.parentId ? 'Background' : 'Fill colour');
  };
  return (
    <Bar>
      <Pop title={n.type === 'frame' ? 'Background colour' : 'Fill colour'} trigger={
        <span className="h-5 w-5 rounded-md ring-1 ring-line" style={shapeSwatchStyle(first)} />
      }>
        <div className="w-60 space-y-2">
          <ColorField color={color} onCommit={setFill} />
          {first && <button onClick={() => commitPatch(n.id, { fills: n.fills.filter((_, k) => k !== i) }, 'Remove fill')}
            className="h-7 w-full rounded-lg bg-panel-3 text-[12px] text-fg hover:brightness-110">No fill</button>}
        </div>
      </Pop>
      {n.type !== 'sticky' && <Border n={n} />}
      {(n.type === 'frame' || n.type === 'rect') && <Radius n={n} />}
      <Transparency n={n} />
      <Effects n={n} />
      {n.type === 'frame' && <><Divider /><LayoutPop n={n} /></>}
      <Divider />
      <LayerActions />
    </Bar>
  );
}

/** Auto-layout direction, gap, padding and alignment of a frame. */
function LayoutPop({ n }: { n: FrameNode }) {
  const set = (patch: Record<string, unknown>, label: string) => commitPatch(n.id, patch, label);
  const p = n.padding;
  const same = p.top === p.right && p.top === p.bottom && p.top === p.left;
  return (
    <Pop title="Layout and spacing" trigger={<LayoutGrid size={16} className={n.layout !== 'none' ? 'text-accent-fg' : 'text-fg'} />}>
      <div className="w-64 space-y-3">
        <Segments value={n.layout} onChange={(layout) => set({ layout }, 'Auto layout')}
          options={[{ value: 'none', label: 'Free' }, { value: 'row', label: 'Row' }, { value: 'column', label: 'Column' }]} />
        {n.layout !== 'none' && <>
          <NumberInput label="Gap" value={n.gap} onCommit={(gap) => set({ gap }, 'Gap')} />
          <NumberInput label="Padding" value={same ? p.top : Math.round((p.top + p.right + p.bottom + p.left) / 4)}
            onCommit={(v) => set({ padding: { top: v, right: v, bottom: v, left: v } }, 'Padding')} />
          <div className="grid grid-cols-2 gap-x-3 gap-y-1.5">
            {(['top', 'right', 'bottom', 'left'] as const).map((side) => (
              <NumberInput key={side} label={side[0]!.toUpperCase() + side.slice(1)} value={p[side]} onCommit={(v) => set({ padding: { ...p, [side]: v } }, 'Padding')} />
            ))}
          </div>
          <div className="space-y-1.5">
            <div className="text-[12px] text-fg-muted">Align</div>
            <Segments value={n.align} onChange={(align) => set({ align }, 'Align')}
              options={[{ value: 'start', label: 'Start' }, { value: 'center', label: 'Center' }, { value: 'end', label: 'End' }]} />
            <Segments value={n.justify} onChange={(justify) => set({ justify }, 'Distribute')}
              options={[{ value: 'start', label: 'Start' }, { value: 'center', label: 'Mid' }, { value: 'end', label: 'End' }, { value: 'space-between', label: 'Spread', title: 'Space between' }]} />
          </div>
        </>}
      </div>
    </Pop>
  );
}
