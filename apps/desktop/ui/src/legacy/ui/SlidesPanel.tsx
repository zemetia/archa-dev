import { useRef, useState } from 'react';
import { Copy, Frame, Presentation, Trash2 } from 'lucide-react';
import { componentMeta, instanceOf } from '@archa/core';
import { commit, select, useStore } from '../lib/store';
import { pageRoot } from '../lib/geometry';
import { revealNode, SLIDE_THUMB_BOX, useInViewport, useNodeThumb } from '../lib/thumbs';
import { closeSlidesView, openSlidesView, scrollToSlide } from './SlidesView';
import { cn } from './controls';
import { duplicateSlideOps, moveSlideOps, slideFrames } from '../lib/slides';

const THUMB = SLIDE_THUMB_BOX;

/* Every top-level frame of the page as a picture, at its own aspect ratio — a visual alternative to Layers. The button opens the full slide view (ui/SlidesView.tsx). */
export function SlidesPanel() {
  const doc = useStore((s) => s.doc);
  const viewOpen = useStore((s) => s.slidesView);
  useStore((s) => s.rev);
  const [drag, setDrag] = useState<{ id: string; over: number } | null>(null);
  const list = useRef<HTMLDivElement>(null);
  if (!doc) return null;
  const frames = slideFrames(doc, pageRoot(doc));

  /** Gap index (0..frames.length) the pointer is nearest to. */
  const gapAt = (y: number) => {
    const items = [...(list.current?.querySelectorAll('[data-slide-id]') ?? [])];
    const i = items.findIndex((el) => { const r = el.getBoundingClientRect(); return y < r.top + r.height / 2; });
    return i < 0 ? items.length : i;
  };
  const drop = () => {
    if (!drag) return;
    const from = frames.findIndex((f) => f.id === drag.id);
    const to = drag.over > from ? drag.over - 1 : drag.over;
    setDrag(null);
    const d = useStore.getState().doc;
    if (!d || from < 0 || to === from) return;
    const ops = moveSlideOps(d, pageRoot(d), drag.id, to);
    if (ops.length) void commit('Reorder slides', ops);
  };
  const duplicateSlide = async (id: string) => {
    const d = useStore.getState().doc;
    const r = d && duplicateSlideOps(d, pageRoot(d), id);
    if (r && (await commit('Duplicate slide', r.ops))) select([r.rootId]);
  };
  const deleteSlide = async (id: string) => {
    const d = useStore.getState().doc;
    const n = d?.get(id);
    if (!n) return;
    if (await commit(`Delete ${n.name}`, [{ op: 'delete', id }])) {
      if (useStore.getState().selection.includes(id)) select([]);
    }
  };

  return (
    <>
      <div className="shrink-0 px-3 pb-2">
        <button onClick={() => (viewOpen ? closeSlidesView() : openSlidesView())}
          title={viewOpen ? 'Back to the canvas (Esc)' : 'Show every slide stacked, one under another'}
          className={cn('flex h-8 w-full items-center justify-center gap-2 rounded-lg border transition-colors',
            viewOpen ? 'border-accent bg-accent-soft' : 'border-line bg-panel-2 hover:border-fg-subtle')}>
          <span className={cn('flex items-center gap-2 text-[12px] font-medium', viewOpen ? 'text-accent-fg' : 'text-fg')}>
            <Presentation size={14} />{viewOpen ? 'Back to canvas' : 'Slide view'}
          </span>
        </button>
      </div>
      {frames.length ? (
        <div ref={list} className="min-h-0 flex-1 space-y-3 overflow-y-auto px-3 pb-3 pt-2"
          onDragOver={(e) => { if (!drag) return; e.preventDefault(); e.dataTransfer.dropEffect = 'move'; const over = gapAt(e.clientY); if (over !== drag.over) setDrag({ ...drag, over }); }}
          onDrop={(e) => { e.preventDefault(); drop(); }}>
          {frames.map((f, i) => (
            <div key={f.id} className="relative">
              {drag && drag.over === i && <div className="pointer-events-none absolute inset-x-0 -top-2 h-[3px] rounded-full bg-accent" />}
              {drag && drag.over === frames.length && i === frames.length - 1 && <div className="pointer-events-none absolute inset-x-0 -bottom-2 h-[3px] rounded-full bg-accent" />}
              <Slide id={f.id} index={i + 1} dragging={drag?.id === f.id}
                onDuplicate={() => void duplicateSlide(f.id)} onDelete={() => void deleteSlide(f.id)}
                onDragStart={(e) => { e.dataTransfer.effectAllowed = 'move'; e.dataTransfer.setData('application/x-archa-slide', f.id); setDrag({ id: f.id, over: i }); }}
                onDragEnd={() => setDrag(null)} />
            </div>
          ))}
        </div>
      ) : (
        <div className="flex flex-1 flex-col items-center justify-center gap-2 px-6 text-center text-[12px] text-fg-subtle">
          <Frame size={20} />
          No frames yet. Open the slide view to add one, draw one with F, or ask your agent to design a screen.
        </div>
      )}
    </>
  );
}

function Slide({ id, index, dragging, onDuplicate, onDelete, onDragStart, onDragEnd }: {
  id: string; index: number; dragging: boolean; onDuplicate: () => void; onDelete: () => void;
  onDragStart: (e: React.DragEvent) => void; onDragEnd: () => void;
}) {
  const node = useStore((s) => s.doc?.get(id));
  const selected = useStore((s) => s.selection.includes(id));
  const slideRef = useRef<HTMLDivElement>(null);
  const inView = useInViewport(slideRef, '240px');
  const url = useNodeThumb(id, THUMB, inView || selected, selected ? 2 : inView ? 1 : 0);
  if (!node) return null;
  // Tall pages are capped so one long landing page does not push everything else out of view.
  const h = Math.min(420, Math.round((THUMB * node.height) / Math.max(1, node.width)));
  const tag = componentMeta(node) ? 'Component' : instanceOf(node) ? 'Instance' : null;
  return (
    <div ref={slideRef} data-slide-id={id} draggable onDragStart={onDragStart} onDragEnd={onDragEnd}
      className={cn('group relative', dragging && 'opacity-40')}>
      <div className="mb-1 flex items-center gap-1.5 px-0.5 text-[11px]">
        <span className="font-mono text-fg-subtle">{String(index).padStart(2, '0')}</span>
        <span className={cn('min-w-0 flex-1 truncate', selected ? 'text-accent-fg' : 'text-fg-muted group-hover:text-fg')}>{node.name}</span>
        {tag && <span className="rounded bg-accent-soft px-1 text-[9.5px] font-medium text-accent-fg">{tag}</span>}
        <span className="font-mono text-[10px] text-fg-subtle">{Math.round(node.width)}×{Math.round(node.height)}</span>
      </div>
      <div className="relative">
        <button onClick={() => { if (useStore.getState().slidesView) { select([id]); scrollToSlide(id, 'smooth'); } else revealNode(id); }}
          style={{ height: h }}
          className={cn('flex w-full items-start justify-center overflow-hidden rounded-lg border bg-canvas transition-colors',
            selected ? 'border-accent ring-2 ring-accent-soft' : 'border-line group-hover:border-fg-subtle')}>
          {url ? <img src={url} alt="" draggable={false} className="max-h-full w-full object-contain object-top" /> : <div className="h-full w-full animate-pulse bg-panel-2" />}
        </button>
        <div className="absolute right-1 top-1 flex gap-0.5 opacity-0 transition-opacity group-hover:opacity-100">
          <button title="Duplicate slide" onClick={(e) => { e.stopPropagation(); onDuplicate(); }} className="flex h-6 w-6 items-center justify-center rounded-md bg-panel/90 text-fg-muted shadow hover:text-fg"><Copy size={12} /></button>
          <button title="Delete slide" onClick={(e) => { e.stopPropagation(); onDelete(); }} className="flex h-6 w-6 items-center justify-center rounded-md bg-panel/90 text-fg-muted shadow hover:text-danger"><Trash2 size={12} /></button>
        </div>
      </div>
    </div>
  );
}
