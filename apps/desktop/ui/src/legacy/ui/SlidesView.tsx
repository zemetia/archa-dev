import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { ArrowLeft, Check, ChevronDown, Circle, Copy, Globe, Image as ImageIcon, Play, Plus, Square, Trash2, Triangle, Type, X } from 'lucide-react';
import type { NodeInput } from '@archa/schema';
import { commit, select, toast, useStore } from '../lib/store';
import { pageRoot } from '../lib/geometry';
import { revealNode, SLIDE_THUMB_BOX, useInViewport, useNodeThumb } from '../lib/thumbs';
import { importFile, place } from '../lib/importers';
import {
  SLIDE_PRESETS, defaultSizeAt, duplicateSlideOps, moveSlideOps, newSlideOps, parseSize, presetFor, resizeSlideOps, sizeLabel, slideFrames, type SlideSize,
} from '../lib/slides';
import { ContextToolbar } from './toolbars/ContextToolbar';
import { cn } from './controls';

/** Height of the top bar plus the contextual toolbar row under it; the slide is fitted below. */
const TOP = 112;
/** Height of the slide strip at the bottom. */
const STRIP = 148;
const SIDE = 32;

/*
 * Canva-like slide editor (blueprint APP_UI/05). The real canvas stays underneath: the view fits the
 * camera on one slide and covers everything around it, so selecting, typing, moving, resizing,
 * rotating, undo and the agents all work on the one document with no copy. The top bar adds
 * elements, the contextual toolbar edits the selected one, and the strip at the bottom reorders
 * (drag), adds, duplicates and deletes slides — the order the exports and the presenter follow.
 */
export function SlidesView() {
  const open = useStore((s) => s.slidesView);
  const doc = useStore((s) => s.doc);
  useStore((s) => s.rev);
  const selection = useStore((s) => s.selection);
  const camera = useStore((s) => s.camera);
  const [active, setActive] = useState<string | null>(null);
  const [hole, setHole] = useState<{ x: number; y: number; width: number; height: number } | null>(null);
  const [presenting, setPresenting] = useState<number | null>(null);
  const holeRef = useRef<HTMLDivElement>(null);

  const root = doc ? pageRoot(doc) : null;
  const slides = doc && root ? slideFrames(doc, root) : [];
  const current = slides.find((n) => n.id === active) ?? slides[0];

  // The slide holding the selection becomes the open slide (clicks on the canvas, the Layers panel, agents).
  useEffect(() => {
    if (!open || !doc || !root) return;
    let n = selection[0] ? doc.get(selection[0]) : undefined;
    while (n?.parentId && n.parentId !== root) n = doc.get(n.parentId);
    if (n && n.parentId === root && n.type === 'frame' && n.visible) setActive(n.id);
  }, [open, selection, doc, root]);

  useLayoutEffect(() => {
    const el = holeRef.current;
    if (!open || !el) return;
    const measure = () => setHole({ x: el.offsetLeft, y: el.offsetTop, width: el.clientWidth, height: el.clientHeight });
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, [open]);

  // Fit the camera on the open slide whenever it, its size or the space for it changes.
  const fitKey = current && hole ? `${current.id}:${current.width}:${current.height}:${hole.width}:${hole.height}` : '';
  useLayoutEffect(() => {
    if (!open || !fitKey) return;
    fitSlide(current!.id, hole!);
  }, [open, fitKey]);

  if (!open || !doc || !root) return null;

  const add = async (at: number, size: SlideSize) => {
    const d = useStore.getState().doc;
    if (!d) return;
    const r = newSlideOps(d, pageRoot(d), at, size);
    if (await commit(`Add ${r.name}`, r.ops)) { setActive(r.rootId); select([]); }
  };
  const duplicateSlide = async (id: string) => {
    const d = useStore.getState().doc;
    const r = d && duplicateSlideOps(d, pageRoot(d), id);
    if (r && (await commit('Duplicate slide', r.ops))) { setActive(r.rootId); select([]); }
  };
  const deleteSlide = async (id: string) => {
    const i = slides.findIndex((n) => n.id === id);
    const n = slides[i];
    if (!n) return;
    if (await commit(`Delete ${n.name}`, [{ op: 'delete', id }])) {
      setActive((slides[i + 1] ?? slides[i - 1])?.id ?? null);
      select([]);
    }
  };
  const moveSlide = async (id: string, to: number) => {
    const d = useStore.getState().doc;
    if (!d) return;
    const ops = moveSlideOps(d, pageRoot(d), id, to);
    if (ops.length) await commit('Reorder slides', ops);
  };
  const center = () => {
    const d = useStore.getState().doc;
    if (!d || !current) return undefined;
    const b = d.worldBounds(current.id);
    return { x: b.x + b.width / 2, y: b.y + b.height / 2 };
  };

  // Everything around the open slide is covered; a press there clears the selection like an empty canvas.
  const b = current ? doc.worldBounds(current.id) : null;
  const r = b ? { x: b.x * camera.zoom + camera.x, y: b.y * camera.zoom + camera.y, width: b.width * camera.zoom, height: b.height * camera.zoom } : null;
  const clear = (e: React.PointerEvent) => { e.stopPropagation(); select([]); useStore.setState({ editingText: null, interactEmbed: null }); };
  const index = current ? slides.indexOf(current) : -1;

  return (
    <>
      {r ? (
        <>
          <div onPointerDown={clear} className="absolute inset-x-0 top-0 z-[25] bg-canvas" style={{ height: Math.max(0, r.y) }} />
          <div onPointerDown={clear} className="absolute inset-x-0 bottom-0 z-[25] bg-canvas" style={{ top: Math.max(0, r.y + r.height) }} />
          <div onPointerDown={clear} className="absolute left-0 z-[25] bg-canvas" style={{ top: r.y, height: r.height, width: Math.max(0, r.x) }} />
          <div onPointerDown={clear} className="absolute right-0 z-[25] bg-canvas" style={{ top: r.y, height: r.height, left: Math.max(0, r.x + r.width) }} />
        </>
      ) : <div className="absolute inset-0 z-[25] bg-canvas" />}
      <div ref={holeRef} className="pointer-events-none absolute" style={{ top: TOP, bottom: STRIP, left: SIDE, right: SIDE }} />

      <div className="absolute inset-x-0 top-0 z-40 flex h-12 items-center gap-2 border-b border-line bg-panel px-3">
        <button onClick={() => closeSlidesView()} title="Back to canvas (Esc)" className="flex h-8 items-center gap-1.5 rounded-lg px-2.5 hover:bg-panel-2">
          <span className="flex items-center gap-1.5 text-[12px] font-medium text-fg-muted"><ArrowLeft size={15} />Canvas</span>
        </button>
        <div className="h-5 w-px bg-line" />
        {current ? (
          <>
            <div className="min-w-0 max-w-[220px] truncate text-[13px] font-semibold text-fg">{current.name}</div>
            <div className="font-mono text-[11px] text-fg-subtle">{index + 1}/{slides.length}</div>
            <SizeMenu size={{ width: current.width, height: current.height }} onPick={async (size) => {
              const ops = resizeSlideOps(current, size);
              if (ops.length) await commit(`Resize ${current.name}`, ops);
            }} />
          </>
        ) : <div className="text-[13px] font-semibold text-fg">Slides</div>}
        <div className="flex-1" />
        {current && <AddElements at={center} slideWidth={current.width} />}
        {current && <div className="h-5 w-px bg-line" />}
        <button title="Present from this slide" disabled={!slides.length} onClick={() => setPresenting(Math.max(0, index))}
          className="flex h-8 items-center gap-1.5 rounded-lg px-2.5 hover:bg-panel-2 disabled:opacity-40">
          <span className="flex items-center gap-1.5 text-[12px] font-medium text-fg"><Play size={14} />Present</span>
        </button>
        <AddButton label="Add slide" initial={defaultSizeAt(slides, index + 1)} onAdd={(size) => add(index + 1, size)} variant="bar" />
      </div>

      <div className="pointer-events-none absolute inset-x-0 top-[56px] z-40 flex justify-center px-3"><ContextToolbar /></div>

      {!slides.length && (
        <div className="absolute inset-0 z-30 flex flex-col items-center justify-center gap-3 text-center text-[13px] text-fg-muted">
          No slides yet. Start with a size.
          <AddButton label="Add first slide" initial={defaultSizeAt(slides, 0)} onAdd={(size) => add(0, size)} variant="bar" />
        </div>
      )}

      <SlideStrip ids={slides.map((n) => n.id)} active={current?.id ?? null}
        onOpen={(id) => { setActive(id); select([]); }} onMove={moveSlide} onDuplicate={duplicateSlide} onDelete={deleteSlide}
        onAdd={(size) => add(slides.length, size)} addSize={defaultSizeAt(slides, slides.length)} />

      {presenting !== null && slides.length > 0 && (
        <Presenter ids={slides.map((n) => n.id)} start={Math.min(presenting, slides.length - 1)} onClose={(at) => { setPresenting(null); const id = slides[at]?.id; if (id) setActive(id); }} />
      )}
    </>
  );
}

function fitSlide(id: string, hole: { x: number; y: number; width: number; height: number }) {
  const d = useStore.getState().doc;
  if (!d?.get(id)) return;
  const b = d.worldBounds(id);
  const zoom = Math.max(0.02, Math.min(hole.width / Math.max(1, b.width), hole.height / Math.max(1, b.height)));
  useStore.setState({ camera: { zoom, x: hole.x + hole.width / 2 - (b.x + b.width / 2) * zoom, y: hole.y + hole.height / 2 - (b.y + b.height / 2) * zoom } });
}

export function openSlidesView() {
  useStore.setState({ slidesView: true, contextMenu: null, editingText: null, tool: 'select' });
}

/** Back to the canvas, framed on the selected layer when there is one. */
export function closeSlidesView() {
  useStore.setState({ slidesView: false, editingText: null });
  const id = useStore.getState().selection[0];
  if (id) requestAnimationFrame(() => { revealNode(id); });
}

/** Opens slide `id` in the slide view (the Slides tab uses this). */
export function scrollToSlide(id: string, _behavior?: ScrollBehavior) {
  if (useStore.getState().doc?.get(id)) select([id]);
}

/** Text, picture, shapes, frame and website, added at the middle of the open slide. */
function AddElements({ at, slideWidth }: { at: () => { x: number; y: number } | undefined; slideWidth: number }) {
  const [menu, setMenu] = useState<'shape' | 'web' | null>(null);
  const [url, setUrl] = useState('https://');
  const k = Math.max(0.25, slideWidth / 1920);
  const put = async (input: Record<string, unknown>, label: string, edit = false) => {
    setMenu(null);
    const id = await place(input as unknown as NodeInput, at(), label);
    if (id && edit) useStore.setState({ editingText: id });
  };
  const pickImage = () => {
    const input = document.createElement('input');
    input.type = 'file';
    input.accept = 'image/png,image/jpeg,image/webp,image/gif,image/svg+xml,.svg';
    input.onchange = async () => {
      const file = input.files?.[0];
      if (file) await importFile(file, at()).catch((e: Error) => toast(`Import failed: ${e.message}`, 'error'));
    };
    input.click();
  };
  const addWeb = () => {
    const raw = url.trim();
    if (!raw || raw === 'https://') return;
    const href = /^[a-z][a-z0-9+.-]*:/i.test(raw) ? raw : `https://${raw}`;
    const w = Math.round(1280 * k), h = Math.round(800 * k);
    void put({ type: 'embed', name: 'Website', url: href, width: w, height: h }, 'Add website');
  };
  const btn = 'flex h-8 items-center gap-1.5 rounded-lg px-2 text-[12px] font-medium text-fg-muted hover:bg-panel-2 hover:text-fg';
  return (
    <div className="relative flex items-center gap-0.5">
      <button title="Add text" className={btn} onClick={() => put({ type: 'text', name: 'Text', text: 'Add a heading', fontSize: Math.round(72 * k), fontWeight: 700, width: Math.round(900 * k), textSizing: 'auto-height', fills: ['#111111'] }, 'Add text', true)}><Type size={15} />Text</button>
      <button title="Add an image from a file (or paste one)" className={btn} onClick={pickImage}><ImageIcon size={15} />Image</button>
      <button title="Add a shape or frame" className={cn(btn, menu === 'shape' && 'bg-panel-2 text-fg')} onClick={() => setMenu(menu === 'shape' ? null : 'shape')}><Square size={15} />Shape<ChevronDown size={12} /></button>
      <button title="Add a live website" className={cn(btn, menu === 'web' && 'bg-panel-2 text-fg')} onClick={() => setMenu(menu === 'web' ? null : 'web')}><Globe size={15} />Website</button>
      {menu && <Popover onClose={() => setMenu(null)}>
        {menu === 'shape' ? (
          <div className="flex flex-col p-1">
            {([
              ['Rectangle', <Square key="r" size={14} />, { type: 'rect', name: 'Rectangle', width: 400 * k, height: 400 * k, fills: ['#d4d4d8'] }],
              ['Rounded', <Square key="q" size={14} />, { type: 'rect', name: 'Rectangle', width: 400 * k, height: 400 * k, cornerRadius: 40 * k, fills: ['#d4d4d8'] }],
              ['Ellipse', <Circle key="e" size={14} />, { type: 'ellipse', name: 'Ellipse', width: 400 * k, height: 400 * k, fills: ['#d4d4d8'] }],
              ['Triangle', <Triangle key="t" size={14} />, { type: 'polygon', name: 'Triangle', sides: 3, width: 400 * k, height: 400 * k, fills: ['#d4d4d8'] }],
              ['Frame', <Square key="f" size={14} strokeDasharray="3 3" />, { type: 'frame', name: 'Frame', width: 640 * k, height: 400 * k, fills: ['#f4f4f5'], cornerRadius: 16 * k }],
              ['Auto-layout frame', <Square key="a" size={14} strokeDasharray="3 3" />, { type: 'frame', name: 'Stack', width: 640 * k, height: 400 * k, fills: ['#f4f4f5'], layout: 'column', gap: 16 * k, padding: { top: 32 * k, right: 32 * k, bottom: 32 * k, left: 32 * k } }],
            ] as const).map(([label, icon, input]) => (
              <button key={label} onClick={() => put(input as Record<string, unknown>, `Add ${label.toLowerCase()}`)}
                className="flex items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-[12px] text-fg hover:bg-panel-2">
                <span className="text-fg-muted">{icon}</span>{label}
              </button>
            ))}
          </div>
        ) : (
          <form className="flex w-[300px] items-center gap-1.5 p-2" onSubmit={(e) => { e.preventDefault(); addWeb(); }}>
            <input autoFocus aria-label="Website address" value={url} onChange={(e) => setUrl(e.target.value)} spellCheck={false}
              className="h-8 min-w-0 flex-1 rounded-md bg-panel-2 px-2 font-mono text-[11.5px] text-fg ring-1 ring-line focus:ring-accent" />
            <button type="submit" className="h-8 shrink-0 rounded-md bg-accent px-3"><span className="text-[12px] font-medium text-white">Add</span></button>
          </form>
        )}
      </Popover>}
    </div>
  );
}

function Popover({ children, onClose }: { children: React.ReactNode; onClose: () => void }) {
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const close = (e: PointerEvent) => { if (!box.current?.parentElement?.contains(e.target as Node)) onClose(); };
    window.addEventListener('pointerdown', close, true);
    return () => { window.removeEventListener('pointerdown', close, true); };
  }, [onClose]);
  return (
    <div ref={box} onKeyDown={(e) => { if (e.key === 'Escape') { e.stopPropagation(); onClose(); } }}
      className="absolute right-0 top-full z-50 mt-2 rounded-xl border border-line bg-panel shadow-2xl shadow-black/50">{children}</div>
  );
}

/** Slide thumbnails along the bottom: click opens, drag reorders, hover shows duplicate / delete. */
function SlideStrip({ ids, active, onOpen, onMove, onDuplicate, onDelete, onAdd, addSize }: {
  ids: string[]; active: string | null; onOpen: (id: string) => void; onMove: (id: string, to: number) => void;
  onDuplicate: (id: string) => void; onDelete: (id: string) => void; onAdd: (s: SlideSize) => void; addSize: SlideSize;
}) {
  const [drag, setDrag] = useState<{ id: string; over: number } | null>(null);
  const list = useRef<HTMLDivElement>(null);
  // The open slide stays in view in the strip.
  useEffect(() => {
    if (active) list.current?.querySelector(`[data-strip-id="${CSS.escape(active)}"]`)?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  }, [active]);
  /** Gap index (0..ids.length) the pointer is nearest to. */
  const gapAt = (x: number) => {
    const items = [...(list.current?.querySelectorAll('[data-strip-id]') ?? [])];
    const i = items.findIndex((el) => { const r = el.getBoundingClientRect(); return x < r.left + r.width / 2; });
    return i < 0 ? items.length : i;
  };
  const drop = () => {
    if (!drag) return;
    const from = ids.indexOf(drag.id);
    const to = drag.over > from ? drag.over - 1 : drag.over;
    setDrag(null);
    if (from >= 0 && to !== from) onMove(drag.id, to);
  };
  return (
    <div className="absolute inset-x-0 bottom-0 z-40 flex items-center gap-3 border-t border-line bg-panel pr-4" style={{ height: STRIP - 16 }}>
      <div ref={list} className="flex h-full min-w-0 flex-1 items-center gap-3 overflow-x-auto pl-4 pr-2"
        onDragOver={(e) => { if (!drag) return; e.preventDefault(); e.dataTransfer.dropEffect = 'move'; const over = gapAt(e.clientX); if (over !== drag.over) setDrag({ ...drag, over }); }}
        onDrop={(e) => { e.preventDefault(); drop(); }}>
        {ids.map((id, i) => (
          <div key={id} className="relative flex shrink-0 items-center">
            {drag && drag.over === i && <div className="absolute -left-2 bottom-1 top-1 w-[3px] rounded-full bg-accent" />}
            {drag && drag.over === ids.length && i === ids.length - 1 && <div className="absolute -right-2 bottom-1 top-1 w-[3px] rounded-full bg-accent" />}
            <StripItem id={id} index={i + 1} active={id === active} dragging={drag?.id === id}
              onOpen={() => onOpen(id)} onDuplicate={() => onDuplicate(id)} onDelete={() => onDelete(id)}
              onDragStart={(e) => { e.dataTransfer.effectAllowed = 'move'; e.dataTransfer.setData('application/x-archa-slide', id); setDrag({ id, over: i }); }}
              onDragEnd={() => setDrag(null)} />
          </div>
        ))}
      </div>
      <AddButton label="Add slide" initial={addSize} onAdd={onAdd} variant="tile" up />
    </div>
  );
}

function StripItem({ id, index, active, dragging, onOpen, onDuplicate, onDelete, onDragStart, onDragEnd }: {
  id: string; index: number; active: boolean; dragging: boolean; onOpen: () => void; onDuplicate: () => void; onDelete: () => void;
  onDragStart: (e: React.DragEvent) => void; onDragEnd: () => void;
}) {
  const node = useStore((s) => s.doc?.get(id));
  const itemRef = useRef<HTMLDivElement>(null);
  const inView = useInViewport(itemRef, '200px');
  const url = useNodeThumb(id, SLIDE_THUMB_BOX, inView || active, active ? 2 : inView ? 1 : 0);
  if (!node) return null;
  const ratio = Math.max(1, node.width) / Math.max(1, node.height);
  const h = 84;
  return (
    <div ref={itemRef} data-strip-id={id} draggable onDragStart={onDragStart} onDragEnd={onDragEnd}
      className={cn('group relative flex flex-col items-start gap-1', dragging && 'opacity-40')}>
      <button onClick={onOpen} title={`${index}. ${node.name}`} style={{ height: h, width: Math.min(220, h * ratio) }}
        className={cn('block overflow-hidden rounded-md bg-panel-2 outline-none ring-offset-2 ring-offset-panel',
          active ? 'ring-2 ring-accent' : 'ring-1 ring-line hover:ring-2 hover:ring-fg-subtle')}>
        {url ? <img src={url} alt={node.name} draggable={false} className="h-full w-full object-contain" /> : <div className="h-full w-full animate-pulse bg-panel-2" />}
      </button>
      <div className="flex w-full items-center gap-1">
        <span className={cn('font-mono text-[10.5px]', active ? 'text-accent-fg' : 'text-fg-subtle')}>{index}</span>
        <span className="min-w-0 flex-1 truncate text-[10.5px] text-fg-subtle">{node.name}</span>
      </div>
      <div className="absolute right-1 top-1 flex gap-0.5 opacity-0 transition-opacity group-hover:opacity-100">
        <button title="Duplicate slide" onClick={onDuplicate} className="flex h-6 w-6 items-center justify-center rounded-md bg-panel/90 text-fg-muted shadow hover:text-fg"><Copy size={12} /></button>
        <button title="Delete slide" onClick={onDelete} className="flex h-6 w-6 items-center justify-center rounded-md bg-panel/90 text-fg-muted shadow hover:text-danger"><Trash2 size={12} /></button>
      </div>
    </div>
  );
}

/** Full-screen slideshow in slide order: arrows, space and clicks step, Esc leaves. */
function Presenter({ ids, start, onClose }: { ids: string[]; start: number; onClose: (at: number) => void }) {
  const [i, setI] = useState(start);
  const box = useRef<HTMLDivElement>(null);
  const at = useRef(start);
  at.current = i;
  useEffect(() => {
    void box.current?.requestFullscreen?.().catch(() => { /* windowed is fine */ });
    const key = (e: KeyboardEvent) => {
      e.stopPropagation();
      if (['ArrowRight', 'ArrowDown', 'PageDown', ' ', 'Enter'].includes(e.key)) setI((n) => Math.min(ids.length - 1, n + 1));
      else if (['ArrowLeft', 'ArrowUp', 'PageUp', 'Backspace'].includes(e.key)) setI((n) => Math.max(0, n - 1));
      else if (e.key === 'Home') setI(0);
      else if (e.key === 'End') setI(ids.length - 1);
      else if (e.key === 'Escape') onClose(at.current);
      e.preventDefault();
    };
    const left = () => { if (!document.fullscreenElement) onClose(at.current); };
    window.addEventListener('keydown', key, true);
    document.addEventListener('fullscreenchange', left);
    return () => {
      window.removeEventListener('keydown', key, true);
      document.removeEventListener('fullscreenchange', left);
      if (document.fullscreenElement) void document.exitFullscreen().catch(() => {});
    };
  }, []);
  const id = ids[i]!;
  return (
    <div ref={box} className="fixed inset-0 z-[200] flex items-center justify-center bg-black"
      onClick={(e) => setI((n) => (e.clientX < window.innerWidth / 3 ? Math.max(0, n - 1) : Math.min(ids.length - 1, n + 1)))}>
      <PresentSlide id={id} />
      <div className="absolute bottom-4 right-5 font-mono text-[12px] text-white/50">{i + 1} / {ids.length}</div>
      <button title="Exit (Esc)" onClick={(e) => { e.stopPropagation(); onClose(at.current); }}
        className="absolute right-4 top-4 flex h-9 w-9 items-center justify-center rounded-full text-white/50 hover:bg-white/10 hover:text-white"><X size={18} /></button>
    </div>
  );
}

function PresentSlide({ id }: { id: string }) {
  const url = useNodeThumb(id, 1920, true, 2);
  return url ? <img src={url} alt="" draggable={false} className="max-h-full max-w-full object-contain" /> : <div className="text-[13px] text-white/40">Loading…</div>;
}

function AddButton({ label, initial, onAdd, variant, up }: { label: string; initial: SlideSize; onAdd: (s: SlideSize) => void; variant: 'bar' | 'tile'; up?: boolean }) {
  const [open, setOpen] = useState(false);
  return (
    <div className="relative">
      {variant === 'tile' ? (
        <button title={label} onClick={() => setOpen(!open)}
          className="flex h-[84px] w-[120px] flex-col items-center justify-center gap-1 rounded-md border border-dashed border-line bg-panel-2/40 hover:border-accent hover:bg-panel-2">
          <span className="text-fg-muted"><Plus size={18} /></span>
          <span className="text-[11px] font-medium text-fg-muted">{label}</span>
        </button>
      ) : (
        <button title={label} onClick={() => setOpen(!open)} className="flex h-8 items-center gap-1.5 rounded-lg bg-accent px-3 hover:brightness-110">
          <span className="flex items-center gap-1.5 text-[12px] font-medium text-white"><Plus size={14} />{label}</span>
        </button>
      )}
      {open && <SizePicker initial={initial} action="Add" onPick={(s) => { setOpen(false); onAdd(s); }} onClose={() => setOpen(false)}
        align="right" up={up} />}
    </div>
  );
}

/** Per-slide quick resize: the current size, opening the same picker. */
function SizeMenu({ size, onPick }: { size: SlideSize; onPick: (s: SlideSize) => void }) {
  const [open, setOpen] = useState(false);
  return (
    <div className="relative">
      <button title="Resize slide" onClick={() => setOpen(!open)} className="flex h-7 items-center gap-1 rounded-md px-2 hover:bg-panel-2">
        <span className="flex items-center gap-1 text-[11.5px] text-fg-muted">{sizeLabel(size)}<ChevronDown size={12} /></span>
      </button>
      {open && <SizePicker initial={{ width: Math.round(size.width), height: Math.round(size.height) }} action="Resize" align="left"
        onPick={(s) => { setOpen(false); onPick(s); }} onClose={() => setOpen(false)} />}
    </div>
  );
}

function SizePicker({ initial, action, onPick, onClose, align, up }: {
  initial: SlideSize; action: string; onPick: (s: SlideSize) => void; onClose: () => void; align: 'right' | 'left'; up?: boolean;
}) {
  const root = useRef<HTMLDivElement>(null);
  const [w, setW] = useState(String(initial.width));
  const [h, setH] = useState(String(initial.height));
  const custom = parseSize(w, h);
  const current = presetFor(initial);

  useEffect(() => {
    const close = (e: PointerEvent) => { if (!root.current?.parentElement?.contains(e.target as Node)) onClose(); };
    window.addEventListener('pointerdown', close, true);
    return () => { window.removeEventListener('pointerdown', close, true); };
  }, [onClose]);

  const groups = ['Presentation', 'Document', 'Social'] as const;
  return (
    <div ref={root} onKeyDown={(e) => { if (e.key === 'Escape') { e.stopPropagation(); onClose(); } }}
      className={cn('absolute z-50 w-[280px] rounded-xl border border-line bg-panel p-1.5 text-left shadow-2xl shadow-black/50',
        up ? 'bottom-full mb-2' : 'top-full mt-2', align === 'right' ? 'right-0' : 'left-0')}>
      <button autoFocus onClick={() => onPick(initial)} className="flex w-full items-center gap-2 rounded-lg px-2.5 py-2 text-left hover:bg-panel-2">
        <span className="min-w-0 flex-1 truncate text-[12.5px] font-medium text-fg">{current ? current.label : 'Same size'}</span>
        <span className="font-mono text-[11px] text-fg-subtle">{initial.width}×{initial.height}</span>
      </button>
      {groups.map((g) => (
        <div key={g} className="mt-1 border-t border-line pt-1">
          <div className="px-2.5 py-1 text-[11px] text-fg-subtle">{g}</div>
          {SLIDE_PRESETS.filter((p) => p.group === g).map((p) => (
            <button key={p.id} onClick={() => onPick({ width: p.width, height: p.height })}
              className="flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-left hover:bg-panel-2">
              <Ratio w={p.width} h={p.height} />
              <span className="min-w-0 flex-1 truncate text-[12px] text-fg">{p.label}</span>
              {current?.id === p.id ? <span className="text-accent-fg"><Check size={13} /></span>
                : <span className="font-mono text-[10.5px] text-fg-subtle">{p.width}×{p.height}</span>}
            </button>
          ))}
        </div>
      ))}
      <form className="mt-1 flex items-center gap-1.5 border-t border-line px-1 pb-0.5 pt-2"
        onSubmit={(e) => { e.preventDefault(); if (custom) onPick(custom); }}>
        <SizeInput label="Width" value={w} onChange={setW} />
        <span className="text-[11px] text-fg-subtle">×</span>
        <SizeInput label="Height" value={h} onChange={setH} />
        <button type="submit" disabled={!custom} className="h-7 shrink-0 rounded-md bg-accent px-2.5 disabled:opacity-40">
          <span className="text-[11.5px] font-medium text-white">{action}</span>
        </button>
      </form>
    </div>
  );
}

function SizeInput({ label, value, onChange }: { label: string; value: string; onChange: (v: string) => void }) {
  return (
    <input aria-label={label} title={`Custom ${label.toLowerCase()} (px)`} value={value} inputMode="numeric" spellCheck={false}
      onChange={(e) => onChange(e.target.value)}
      className="h-7 w-0 min-w-0 flex-1 rounded-md bg-panel-2 px-2 font-mono text-[11.5px] text-fg ring-1 ring-line focus:ring-accent" />
  );
}

/** Tiny outline at the preset's ratio, so sizes read at a glance. */
function Ratio({ w, h }: { w: number; h: number }) {
  const k = 14 / Math.max(w, h);
  return (
    <span className="flex h-4 w-4 shrink-0 items-center justify-center">
      <span style={{ width: Math.max(4, w * k), height: Math.max(4, h * k) }} className="rounded-[2px] border border-fg-subtle" />
    </span>
  );
}
