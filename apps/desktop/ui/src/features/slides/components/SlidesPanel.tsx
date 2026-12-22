import { Button, Panel } from '@archa/ui-kit';
import { type DragEvent, type PointerEvent as ReactPointerEvent, useEffect, useRef, useState } from 'react';
import { useSlides } from '../hooks/useSlides';
import {
  defaultSizeAt,
  firstFillHex,
  isSafeEmbedUrl,
  normalizeEmbedUrl,
  parseSize,
  SLIDE_PRESETS,
  sizeLabel,
  type SlideNode,
  type SlideSize,
} from '../state/slidesModel';

export function SlidesPanel() {
  const s = useSlides();
  const [presenting, setPresenting] = useState<number | null>(null);
  const [sizeOpen, setSizeOpen] = useState(false);
  const [webOpen, setWebOpen] = useState(false);
  const [webUrl, setWebUrl] = useState('https://example.com');
  const [editingTextId, setEditingTextId] = useState<string | null>(null);
  const [dragSlide, setDragSlide] = useState<{ id: string; over: number } | null>(null);
  const fileRef = useRef<HTMLInputElement>(null);

  if (!s.documentId) {
    return (
      <Panel title="Slides">
        <p className="text-sm text-ink-muted">Select a document in Canvas first.</p>
      </Panel>
    );
  }

  const active = s.activeSlide;
  const activeIdx = active ? s.slides.findIndex((sl) => sl.id === active.id) : -1;
  const k = active ? Math.max(0.25, active.width / 1920) : 1;
  const selectedNode = s.selectedNodeId ? s.allNodes[s.selectedNodeId] ?? null : null;

  const addText = () => {
    if (!active) return;
    void s
      .addElement({
        type: 'text',
        name: 'Text',
        x: Math.round(active.width * 0.1),
        y: Math.round(active.height * 0.15),
        width: Math.round(900 * k),
        height: Math.round(140 * k),
        text: 'Double-click to edit',
        fontSize: Math.round(72 * k),
        fontWeight: 700,
        fills: [{ type: 'solid', color: '#111827', visible: true }],
      })
      .then((id) => {
        if (id) setEditingTextId(id);
      });
  };

  const addFrame = () => {
    if (!active) return;
    void s.addElement({
      type: 'frame',
      name: 'Frame',
      x: Math.round(active.width * 0.15),
      y: Math.round(active.height * 0.25),
      width: Math.round(640 * k),
      height: Math.round(400 * k),
      cornerRadius: Math.round(16 * k),
      fills: [{ type: 'solid', color: '#f3f4f6', visible: true }],
      clip: true,
      children: [],
    });
  };

  const addWebsite = () => {
    if (!active) return;
    const href = normalizeEmbedUrl(webUrl);
    if (!href) return;
    setWebOpen(false);
    void s.addElement({
      type: 'embed',
      name: 'Website',
      url: href,
      x: Math.round(active.width * 0.1),
      y: Math.round(active.height * 0.15),
      width: Math.round(1280 * k),
      height: Math.round(720 * k),
      cornerRadius: 12,
    });
  };

  const handleImagePick = (file: File | undefined) => {
    if (!file || !active) return;
    const reader = new FileReader();
    reader.onload = () => {
      const src = typeof reader.result === 'string' ? reader.result : '';
      if (!src) return;
      void s.addElement({
        type: 'image',
        name: file.name || 'Image',
        src,
        fit: 'crop',
        x: Math.round(active.width * 0.2),
        y: Math.round(active.height * 0.2),
        width: Math.round(640 * k),
        height: Math.round(480 * k),
        cornerRadius: 0,
      });
    };
    reader.readAsDataURL(file);
  };

  const onStripDrop = () => {
    if (!dragSlide) return;
    const from = s.slides.findIndex((sl) => sl.id === dragSlide.id);
    const to = dragSlide.over > from ? dragSlide.over - 1 : dragSlide.over;
    const id = dragSlide.id;
    setDragSlide(null);
    if (from >= 0 && to !== from) void s.moveSlide(id, to);
  };

  return (
    <div className="flex h-full min-h-[36rem] flex-col gap-3">
      {/* Top toolbar */}
      <div className="flex flex-wrap items-center gap-2 rounded-xl border border-line bg-surface px-3 py-2">
        <div className="text-sm font-semibold text-ink">
          {active ? `${active.name}` : 'Slides'}
        </div>
        {active && (
          <span className="font-mono text-xs text-ink-muted">
            {activeIdx + 1}/{s.slides.length}
          </span>
        )}
        {active && (
          <div className="relative">
            <Button onClick={() => setSizeOpen((v) => !v)}>
              {sizeLabel({ width: active.width, height: active.height })}
            </Button>
            {sizeOpen && (
              <SizeMenu
                initial={{ width: Math.round(active.width), height: Math.round(active.height) }}
                onPick={(size) => {
                  setSizeOpen(false);
                  void s.resizeSlide(active, size);
                }}
                onClose={() => setSizeOpen(false)}
              />
            )}
          </div>
        )}
        <Button onClick={() => void s.undo()}>Undo</Button>
        <Button onClick={() => void s.redo()}>Redo</Button>
        <div className="flex-1" />
        {active && (
          <>
            <Button onClick={addText}>+ Text</Button>
            <Button onClick={() => fileRef.current?.click()}>+ Image</Button>
            <input
              ref={fileRef}
              type="file"
              accept="image/png,image/jpeg,image/webp,image/gif,image/svg+xml"
              className="hidden"
              onChange={(e) => {
                handleImagePick(e.target.files?.[0]);
                e.target.value = '';
              }}
            />
            <Button onClick={addFrame}>+ Frame</Button>
            <div className="relative">
              <Button onClick={() => setWebOpen((v) => !v)}>+ Website</Button>
              {webOpen && (
                <form
                  className="absolute right-0 top-full z-40 mt-1 flex w-80 gap-2 rounded-xl border border-line bg-surface p-2 shadow-lg"
                  onSubmit={(e) => {
                    e.preventDefault();
                    addWebsite();
                  }}
                >
                  <input
                    aria-label="Website URL"
                    value={webUrl}
                    onChange={(e) => setWebUrl(e.target.value)}
                    placeholder="https://example.com"
                    className="min-w-0 flex-1 rounded-lg border border-line px-2 py-1 font-mono text-xs"
                  />
                  <Button type="submit">Add</Button>
                </form>
              )}
            </div>
            <Button onClick={() => setPresenting(Math.max(0, activeIdx))}>Present</Button>
          </>
        )}
        <Button
          onClick={() =>
            void s.addSlide(
              activeIdx >= 0 ? activeIdx + 1 : 0,
              defaultSizeAt(s.slides, activeIdx + 1),
            )
          }
        >
          + Slide
        </Button>
      </div>

      {s.error && <p className="text-xs text-danger">{s.error}</p>}

      {/* Selected element quick inspector */}
      {selectedNode && selectedNode.id !== active?.id && (
        <div className="flex flex-wrap items-center gap-2 rounded-lg border border-line bg-surface px-3 py-1.5 text-xs">
          <span className="font-semibold text-ink">{selectedNode.name}</span>
          <span className="font-mono text-ink-muted">({selectedNode.type})</span>
          {selectedNode.type === 'text' && (
            <>
              <input
                aria-label="Text content"
                className="w-56 rounded border border-line px-2 py-0.5"
                value={selectedNode.text ?? ''}
                onChange={(e) => void s.updateNode(selectedNode.id, { text: e.target.value })}
              />
              <label className="flex items-center gap-1">
                Size
                <input
                  type="number"
                  className="w-16 rounded border border-line px-1 py-0.5"
                  value={Math.round(selectedNode.fontSize ?? 24)}
                  onChange={(e) =>
                    void s.updateNode(selectedNode.id, {
                      fontSize: Math.max(8, Number(e.target.value) || 24),
                    })
                  }
                />
              </label>
            </>
          )}
          {selectedNode.type === 'embed' && (
            <input
              aria-label="Embed URL"
              className="w-72 rounded border border-line px-2 py-0.5 font-mono"
              value={selectedNode.url ?? ''}
              onChange={(e) =>
                void s.updateNode(selectedNode.id, { url: normalizeEmbedUrl(e.target.value) })
              }
            />
          )}
          {selectedNode.type !== 'embed' && selectedNode.type !== 'image' && (
            <label className="flex items-center gap-1">
              Fill
              <input
                type="color"
                value={firstFillHex(selectedNode, '#111827')}
                onChange={(e) =>
                  void s.updateNode(selectedNode.id, {
                    fills: [{ type: 'solid', color: e.target.value, visible: true }],
                  })
                }
              />
            </label>
          )}
          <div className="flex-1" />
          <Button onClick={() => void s.deleteNode(selectedNode.id)}>Delete</Button>
        </div>
      )}

      {/* Editable slide canvas */}
      <div className="relative flex min-h-[22rem] flex-1 items-center justify-center overflow-hidden rounded-xl border border-line bg-surface-muted p-4">
        {!active ? (
          <div className="text-center text-sm text-ink-muted">
            <p className="mb-3">This document has no slides yet.</p>
            <Button onClick={() => void s.addSlide(0, defaultSizeAt([], 0))}>
              Add first slide (16:9)
            </Button>
          </div>
        ) : (
          <SlideStage
            slide={active}
            allNodes={s.allNodes}
            selectedNodeId={s.selectedNodeId}
            editingTextId={editingTextId}
            onSelect={s.setSelectedNodeId}
            onEditText={setEditingTextId}
            onUpdateNode={(id, patch) => void s.updateNode(id, patch)}
          />
        )}
      </div>

      {/* Bottom slide strip with drag-to-reorder */}
      {s.slides.length > 0 && (
        <ul
          aria-label="Slides"
          className="flex items-center gap-3 overflow-x-auto rounded-xl border border-line bg-surface p-2"
          onDragOver={(e) => {
            if (!dragSlide) return;
            e.preventDefault();
          }}
          onDrop={(e) => {
            e.preventDefault();
            onStripDrop();
          }}
        >
          {s.slides.map((sl, i) => (
            <li
              key={sl.id}
              draggable
              onDragStart={(e: DragEvent) => {
                e.dataTransfer.effectAllowed = 'move';
                e.dataTransfer.setData('text/plain', sl.id);
                setDragSlide({ id: sl.id, over: i });
              }}
              onDragOver={(e: DragEvent) => {
                if (!dragSlide) return;
                e.preventDefault();
                if (dragSlide.over !== i) setDragSlide({ ...dragSlide, over: i });
              }}
              onDragEnd={() => setDragSlide(null)}
              className={`group relative flex shrink-0 flex-col gap-1 rounded-lg border p-1.5 ${
                sl.id === active?.id
                  ? 'border-accent ring-2 ring-accent/30'
                  : 'border-line hover:border-ink-muted'
              } ${dragSlide?.id === sl.id ? 'opacity-40' : ''}`}
            >
              {dragSlide && dragSlide.over === i && dragSlide.id !== sl.id && (
                <div className="pointer-events-none absolute -left-2 inset-y-1 w-[3px] rounded-full bg-accent" />
              )}
              <button
                type="button"
                onClick={() => {
                  s.setActiveSlideId(sl.id);
                  s.setSelectedNodeId(null);
                }}
                className="flex h-16 w-28 items-center justify-center overflow-hidden rounded border border-line bg-white text-[10px] text-ink-muted"
                style={{ backgroundColor: firstFillHex(sl, '#ffffff') }}
              >
                <span className="truncate px-1">{sl.name}</span>
              </button>
              <div className="flex items-center justify-between text-[10px] text-ink-muted">
                <span className="font-mono">
                  {i + 1}. {sl.name}
                </span>
                <span className="flex gap-1 opacity-0 group-hover:opacity-100">
                  <button
                    type="button"
                    title="Duplicate slide"
                    onClick={() => void s.duplicateSlide(sl.id)}
                  >
                    Dup
                  </button>
                  <button
                    type="button"
                    title="Delete slide"
                    className="text-danger"
                    onClick={() => void s.deleteSlide(sl.id)}
                  >
                    Del
                  </button>
                </span>
              </div>
            </li>
          ))}
        </ul>
      )}

      {presenting !== null && s.slides.length > 0 && (
        <Presenter
          slides={s.slides}
          allNodes={s.allNodes}
          start={Math.min(presenting, s.slides.length - 1)}
          onClose={(at) => {
            setPresenting(null);
            const target = s.slides[at];
            if (target) s.setActiveSlideId(target.id);
          }}
        />
      )}
    </div>
  );
}

function SlideStage({
  slide,
  allNodes,
  selectedNodeId,
  editingTextId,
  onSelect,
  onEditText,
  onUpdateNode,
}: {
  slide: SlideNode;
  allNodes: Record<string, SlideNode>;
  selectedNodeId: string | null;
  editingTextId: string | null;
  onSelect: (id: string | null) => void;
  onEditText: (id: string | null) => void;
  onUpdateNode: (id: string, patch: Record<string, unknown>) => void;
}) {
  const wrapRef = useRef<HTMLDivElement>(null);
  const [scale, setScale] = useState(0.35);

  useEffect(() => {
    const el = wrapRef.current;
    if (!el) return;
    const measure = () => {
      const r = el.getBoundingClientRect();
      const s = Math.min(r.width / Math.max(1, slide.width), r.height / Math.max(1, slide.height));
      setScale(Math.max(0.05, Math.min(2, s)));
    };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, [slide.width, slide.height]);

  const children = (slide.children ?? [])
    .map((id) => allNodes[id])
    .filter((n): n is SlideNode => Boolean(n && n.visible !== false));

  return (
    <div ref={wrapRef} className="flex size-full items-center justify-center">
      <div
        role="presentation"
        onPointerDown={() => {
          onSelect(null);
          onEditText(null);
        }}
        className="relative shrink-0 overflow-hidden shadow-xl"
        style={{
          width: slide.width * scale,
          height: slide.height * scale,
          backgroundColor: firstFillHex(slide, '#ffffff'),
        }}
      >
        {children.map((node) => (
          <EditableElement
            key={node.id}
            node={node}
            scale={scale}
            selected={selectedNodeId === node.id}
            editing={editingTextId === node.id}
            onSelect={() => onSelect(node.id)}
            onEdit={() => onEditText(node.id)}
            onStopEdit={() => onEditText(null)}
            onCommit={(patch) => onUpdateNode(node.id, patch)}
          />
        ))}
      </div>
    </div>
  );
}

function EditableElement({
  node,
  scale,
  selected,
  editing,
  onSelect,
  onEdit,
  onStopEdit,
  onCommit,
}: {
  node: SlideNode;
  scale: number;
  selected: boolean;
  editing: boolean;
  onSelect: () => void;
  onEdit: () => void;
  onStopEdit: () => void;
  onCommit: (patch: Record<string, unknown>) => void;
}) {
  const textRef = useRef<HTMLTextAreaElement>(null);
  const dragCleanupRef = useRef<(() => void) | null>(null);
  useEffect(() => {
    if (editing) textRef.current?.focus();
  }, [editing]);
  useEffect(() => () => dragCleanupRef.current?.(), []);

  const startDrag = (e: ReactPointerEvent, mode: 'move' | 'resize') => {
    e.stopPropagation();
    onSelect();
    if (editing) return;
    dragCleanupRef.current?.();
    const startX = e.clientX;
    const startY = e.clientY;
    const orig = { x: node.x, y: node.y, width: node.width, height: node.height };
    const cleanup = () => {
      window.removeEventListener('pointerup', up);
      window.removeEventListener('pointercancel', cancel);
      dragCleanupRef.current = null;
    };
    const cancel = () => cleanup();
    const up = (ev: PointerEvent) => {
      cleanup();
      const dx = Math.round((ev.clientX - startX) / scale);
      const dy = Math.round((ev.clientY - startY) / scale);
      if (dx === 0 && dy === 0) return;
      if (mode === 'move') {
        onCommit({ x: orig.x + dx, y: orig.y + dy });
      } else {
        onCommit({
          width: Math.max(40, orig.width + dx),
          height: Math.max(24, orig.height + dy),
        });
      }
    };
    dragCleanupRef.current = cleanup;
    window.addEventListener('pointerup', up);
    window.addEventListener('pointercancel', cancel);
  };

  return (
    <div
      role="application"
      aria-label={node.name}
      onPointerDown={(e) => startDrag(e, 'move')}
      onDoubleClick={(e) => {
        e.stopPropagation();
        if (node.type === 'text') onEdit();
      }}
      className={`absolute select-none ${selected ? 'ring-2 ring-accent' : ''}`}
      style={{
        left: node.x * scale,
        top: node.y * scale,
        width: Math.max(20, node.width) * scale,
        height: Math.max(16, node.height) * scale,
        borderRadius: (node.cornerRadius ?? 0) * scale,
        backgroundColor:
          node.type === 'frame' || node.type === 'rect' || node.type === 'ellipse'
            ? firstFillHex(node, '#e5e7eb')
            : undefined,
        overflow: 'hidden',
      }}
    >
      {node.type === 'text' &&
        (editing ? (
          <textarea
            ref={textRef}
            defaultValue={node.text ?? ''}
            onBlur={(e) => {
              onCommit({ text: e.target.value });
              onStopEdit();
            }}
            onPointerDown={(e) => e.stopPropagation()}
            className="size-full resize-none bg-transparent outline-none"
            style={{
              fontSize: Math.max(10, (node.fontSize ?? 32) * scale),
              fontWeight: node.fontWeight ?? 400,
              color: firstFillHex(node, '#111827'),
            }}
          />
        ) : (
          <div
            className="size-full whitespace-pre-wrap break-words"
            style={{
              fontSize: Math.max(10, (node.fontSize ?? 32) * scale),
              fontWeight: node.fontWeight ?? 400,
              color: firstFillHex(node, '#111827'),
            }}
          >
            {node.text ?? ''}
          </div>
        ))}
      {node.type === 'image' && node.src && (
        <img
          src={node.src}
          alt={node.name}
          draggable={false}
          className="size-full object-cover"
        />
      )}
      {node.type === 'embed' &&
        (isSafeEmbedUrl(node.url) ? (
          <iframe
            src={node.url}
            title={node.name}
            sandbox="allow-scripts allow-forms"
            referrerPolicy="no-referrer"
            className="pointer-events-none size-full border-0 bg-white"
          />
        ) : (
          <div className="flex size-full items-center justify-center bg-surface-muted p-2 text-center text-xs text-danger">
            Blocked unsafe embed URL
          </div>
        ))}
      {selected && (
        <button
          type="button"
          aria-label="Resize element"
          onPointerDown={(e) => startDrag(e, 'resize')}
          className="absolute bottom-0 right-0 size-3 cursor-se-resize bg-accent"
          title="Resize"
        />
      )}
    </div>
  );
}

function SizeMenu({
  initial,
  onPick,
  onClose,
}: {
  initial: SlideSize;
  onPick: (size: SlideSize) => void;
  onClose: () => void;
}) {
  const [w, setW] = useState(String(initial.width));
  const [h, setH] = useState(String(initial.height));
  const custom = parseSize(w, h);
  return (
    <div className="absolute left-0 top-full z-40 mt-1 w-64 rounded-xl border border-line bg-surface p-2 text-xs shadow-lg">
      {SLIDE_PRESETS.map((p) => (
        <button
          key={p.id}
          type="button"
          onClick={() => onPick({ width: p.width, height: p.height })}
          className="flex w-full items-center justify-between rounded px-2 py-1 hover:bg-surface-muted"
        >
          <span>{p.label}</span>
          <span className="font-mono text-ink-muted">
            {p.width}×{p.height}
          </span>
        </button>
      ))}
      <form
        className="mt-2 flex items-center gap-1 border-t border-line pt-2"
        onSubmit={(e) => {
          e.preventDefault();
          if (custom) onPick(custom);
        }}
      >
        <input
          aria-label="Width"
          value={w}
          onChange={(e) => setW(e.target.value)}
          className="w-0 flex-1 rounded border border-line px-1 py-0.5 font-mono"
        />
        <span>×</span>
        <input
          aria-label="Height"
          value={h}
          onChange={(e) => setH(e.target.value)}
          className="w-0 flex-1 rounded border border-line px-1 py-0.5 font-mono"
        />
        <Button type="submit" disabled={!custom}>
          Set
        </Button>
      </form>
      <button
        type="button"
        onClick={onClose}
        className="mt-1 w-full rounded px-2 py-1 text-center text-ink-muted hover:bg-surface-muted"
      >
        Close
      </button>
    </div>
  );
}

function Presenter({
  slides,
  allNodes,
  start,
  onClose,
}: {
  slides: SlideNode[];
  allNodes: Record<string, SlideNode>;
  start: number;
  onClose: (at: number) => void;
}) {
  const [i, setI] = useState(start);
  const dialogRef = useRef<HTMLDialogElement>(null);
  const atRef = useRef(start);
  const onCloseRef = useRef(onClose);
  atRef.current = i;
  onCloseRef.current = onClose;

  useEffect(() => {
    void dialogRef.current?.requestFullscreen?.().catch(() => {
      /* windowed fallback is fine */
    });
    const onKey = (e: KeyboardEvent) => {
      if (['ArrowRight', 'ArrowDown', 'PageDown', ' ', 'Enter'].includes(e.key)) {
        e.preventDefault();
        setI((n) => Math.min(slides.length - 1, n + 1));
      } else if (['ArrowLeft', 'ArrowUp', 'PageUp', 'Backspace'].includes(e.key)) {
        e.preventDefault();
        setI((n) => Math.max(0, n - 1));
      } else if (e.key === 'Home') {
        e.preventDefault();
        setI(0);
      } else if (e.key === 'End') {
        e.preventDefault();
        setI(slides.length - 1);
      } else if (e.key === 'Escape') {
        e.preventDefault();
        onCloseRef.current(atRef.current);
      }
    };
    const onFullscreenChange = () => {
      if (!document.fullscreenElement) onCloseRef.current(atRef.current);
    };
    window.addEventListener('keydown', onKey, true);
    document.addEventListener('fullscreenchange', onFullscreenChange);
    return () => {
      window.removeEventListener('keydown', onKey, true);
      document.removeEventListener('fullscreenchange', onFullscreenChange);
      if (document.fullscreenElement) {
        void document.exitFullscreen?.().catch(() => undefined);
      }
    };
  }, [slides.length]);

  const active = slides[i];
  if (!active) return null;

  return (
    <dialog
      ref={dialogRef}
      open
      aria-label="Presentation"
      className="fixed inset-0 z-[200] m-0 flex size-full max-h-none max-w-none items-center justify-center border-0 bg-black p-8"
      onClick={(e) =>
        setI((n) =>
          e.clientX < window.innerWidth / 3
            ? Math.max(0, n - 1)
            : Math.min(slides.length - 1, n + 1),
        )
      }
      onKeyDown={() => undefined}
    >
      <div className="size-full max-h-full max-w-full">
        <SlideStage
          slide={active}
          allNodes={allNodes}
          selectedNodeId={null}
          editingTextId={null}
          onSelect={() => undefined}
          onEditText={() => undefined}
          onUpdateNode={() => undefined}
        />
      </div>
      <div className="absolute bottom-4 right-5 font-mono text-xs text-white/60">
        {i + 1} / {slides.length}
      </div>
      <button
        type="button"
        onClick={(e) => {
          e.stopPropagation();
          onClose(atRef.current);
        }}
        className="absolute right-4 top-4 rounded-lg bg-white/10 px-3 py-1 text-xs text-white hover:bg-white/20"
      >
        Exit (Esc)
      </button>
    </dialog>
  );
}
