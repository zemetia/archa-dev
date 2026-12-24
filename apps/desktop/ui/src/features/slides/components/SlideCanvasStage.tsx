import { type ArchaDocument, subtreeHash } from '@archa/core';
import {
  drawNode,
  onFontLoaded,
  onImageLoaded,
  renderNodePng,
} from '@archa/render';
import { colorToCss, type EmbedNode, type Node, type TextNode } from '@archa/schema';
import {
  type PointerEvent as ReactPointerEvent,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from 'react';
import {
  computeSlideScale,
  findSlideNodeAt,
  nodeBoundsInSlide,
} from '../state/slideDocAdapter';
import { firstFillHex, isSafeEmbedUrl, type SlideNode } from '../state/slidesModel';

// ---------------------------------------------------------------------------
// Shared lazy thumbnail queue & cache (keeps 10-11+ slide decks lag-free)
// ---------------------------------------------------------------------------

const thumbCache = new Map<string, string>();
const MAX_THUMB_ENTRIES = 200;
const MAX_CONCURRENT_THUMBS = 2;

let activeThumbJobs = 0;
const thumbQueue: Array<() => void> = [];

function scheduleThumbJob<T>(fn: () => Promise<T>): Promise<T> {
  return new Promise<T>((resolve, reject) => {
    const run = () => {
      activeThumbJobs += 1;
      fn()
        .then(resolve, reject)
        .finally(() => {
          activeThumbJobs -= 1;
          const next = thumbQueue.shift();
          if (next) next();
        });
    };
    if (activeThumbJobs < MAX_CONCURRENT_THUMBS) run();
    else thumbQueue.push(run);
  });
}

/**
 * Observes whether an element is near the viewport so offscreen slide thumbnails
 * are virtualized and not rasterized until scrolled into view.
 */
export function useInViewport<T extends Element>(
  ref: React.RefObject<T | null>,
  rootMargin = '160px',
): boolean {
  const [visible, setVisible] = useState(
    () => typeof IntersectionObserver === 'undefined',
  );

  useEffect(() => {
    const el = ref.current;
    if (!el || typeof IntersectionObserver === 'undefined') {
      setVisible(true);
      return;
    }
    const io = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting)) {
          setVisible(true);
        }
      },
      { rootMargin },
    );
    io.observe(el);
    return () => io.disconnect();
  }, [ref, rootMargin]);

  return visible;
}

/**
 * Lazily renders a single slide thumbnail using the full `@archa/render` pipeline.
 * Offscreen slides stay lightweight placeholders; visible slides are queued with bounded
 * concurrency and cached by subtree hash.
 */
export function SlideThumb({
  doc,
  slideId,
  name,
  width,
  height,
  fallbackColor = '#ffffff',
  box = 220,
}: {
  doc: ArchaDocument | null;
  slideId: string;
  name: string;
  width: number;
  height: number;
  fallbackColor?: string;
  box?: number;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const inView = useInViewport(ref, '180px');
  const hash = doc?.get(slideId) ? subtreeHash(doc, slideId) : null;
  const key = hash ? `${slideId}:${hash}:${box}` : null;
  const [url, setUrl] = useState<string | null>(() =>
    key ? (thumbCache.get(key) ?? null) : null,
  );

  useEffect(() => {
    if (!doc || !key || !inView) return;
    const hit = thumbCache.get(key);
    if (hit) {
      setUrl(hit);
      return;
    }
    let live = true;
    const timer = window.setTimeout(() => {
      const node = doc.get(slideId);
      if (!node || !live) return;
      const scale = Math.min(2, (box * 2) / Math.max(1, node.width, node.height));
      void scheduleThumbJob(() => renderNodePng(doc, slideId, scale))
        .then((png) => {
          const data = `data:image/png;base64,${png}`;
          thumbCache.set(key, data);
          if (thumbCache.size > MAX_THUMB_ENTRIES) {
            const oldest = thumbCache.keys().next().value;
            if (oldest) thumbCache.delete(oldest);
          }
          if (live) setUrl(data);
        })
        .catch(() => {
          // A node deleted mid-render simply leaves the previous placeholder/thumbnail.
        });
    }, 120);
    return () => {
      live = false;
      window.clearTimeout(timer);
    };
  }, [doc, key, slideId, box, inView]);

  const ratio = Math.max(1, width) / Math.max(1, height);
  const h = 64;
  const w = Math.min(148, Math.max(48, Math.round(h * ratio)));

  return (
    <div
      ref={ref}
      className="flex shrink-0 items-center justify-center overflow-hidden rounded border border-line"
      style={{ width: w, height: h, backgroundColor: fallbackColor }}
    >
      {url ? (
        <img
          src={url}
          alt={name}
          draggable={false}
          className="size-full object-contain"
        />
      ) : (
        <span className="truncate px-1 text-[10px] text-ink-muted">{name}</span>
      )}
    </div>
  );
}

// ---------------------------------------------------------------------------
// Full Canvas Slide Stage (uses @archa/render drawNode — exact editor parity)
// ---------------------------------------------------------------------------

type DragPreview = {
  id: string;
  mode: 'move' | 'resize';
  dx: number;
  dy: number;
};

/**
 * Full canvas renderer for a single slide, backed by `@archa/render` (`drawNode`),
 * with Canva-like in-place editing (select nested nodes, drag-move, corner resize,
 * double-click inline text editing, and interactive safe `<iframe>` overlays for embeds).
 */
export function SlideCanvasStage({
  doc,
  slide,
  selectedNodeId,
  editingTextId,
  readOnly = false,
  onSelect,
  onEditText,
  onUpdateNode,
}: {
  doc: ArchaDocument | null;
  slide: SlideNode;
  selectedNodeId: string | null;
  editingTextId: string | null;
  readOnly?: boolean;
  onSelect: (id: string | null) => void;
  onEditText: (id: string | null) => void;
  onUpdateNode: (id: string, patch: Record<string, unknown>) => void;
}) {
  const wrapRef = useRef<HTMLDivElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const textRef = useRef<HTMLTextAreaElement>(null);
  const dragCleanupRef = useRef<(() => void) | null>(null);

  const [scale, setScale] = useState(0.35);
  const [preview, setPreview] = useState<DragPreview | null>(null);
  const [interactingEmbedId, setInteractingEmbedId] = useState<string | null>(null);
  const [renderTick, setRenderTick] = useState(0);

  // Fit the slide cleanly into the available stage area.
  useLayoutEffect(() => {
    const el = wrapRef.current;
    if (!el) return;
    const measure = () => {
      const r = el.getBoundingClientRect();
      setScale(computeSlideScale(slide.width, slide.height, r.width, r.height));
    };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, [slide.width, slide.height]);

  // Repaint automatically when fonts or images finish loading.
  useEffect(() => {
    const offFont = onFontLoaded(() => setRenderTick((t) => t + 1));
    const offImage = onImageLoaded(() => setRenderTick((t) => t + 1));
    return () => {
      offFont();
      offImage();
    };
  }, []);

  useEffect(() => {
    if (editingTextId) textRef.current?.focus();
  }, [editingTextId]);

  useEffect(() => {
    if (selectedNodeId !== interactingEmbedId) setInteractingEmbedId(null);
  }, [selectedNodeId, interactingEmbedId]);

  useEffect(() => () => dragCleanupRef.current?.(), []);

  // Draw the slide using the exact same `@archa/render` pipeline as the main canvas editor.
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || !doc) return;
    const slideNode = doc.get(slide.id);
    if (!slideNode) return;

    const dpr = Math.max(1, window.devicePixelRatio || 1);
    const cssW = Math.max(1, Math.round(slide.width * scale));
    const cssH = Math.max(1, Math.round(slide.height * scale));
    if (canvas.width !== Math.round(cssW * dpr) || canvas.height !== Math.round(cssH * dpr)) {
      canvas.width = Math.round(cssW * dpr);
      canvas.height = Math.round(cssH * dpr);
    }

    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, canvas.width, canvas.height);

    // Paint slide backdrop before drawing subtree in slide-local coordinates.
    ctx.save();
    ctx.scale(dpr * scale, dpr * scale);
    ctx.translate(-slideNode.x, -slideNode.y);
    ctx.imageSmoothingQuality = 'high';

    // Apply live drag preview transform without mutating the document or sending IPC per frame.
    const anim =
      preview && preview.mode === 'move'
        ? new Map([[preview.id, { dx: preview.dx, dy: preview.dy }]])
        : undefined;

    drawNode(ctx, doc, slideNode, anim);
    ctx.restore();
  }, [doc, slide.id, slide.width, slide.height, scale, preview, renderTick]);

  // Visible embed nodes inside the slide (including nested inside visible frames/groups).
  const embeds = useMemo(() => {
    if (!doc?.get(slide.id)) return [] as EmbedNode[];
    const isVisibleInSlide = (n: Node): boolean => {
      let cur: Node | undefined = n;
      while (cur && cur.id !== slide.id) {
        if (!cur.visible) return false;
        cur = cur.parentId ? doc.get(cur.parentId) : undefined;
      }
      return cur?.id === slide.id;
    };
    return [...doc.walk(slide.id)].filter(
      (n): n is EmbedNode => n.id !== slide.id && n.type === 'embed' && isVisibleInSlide(n),
    );
  }, [doc, slide.id]);

  const selectedBounds = useMemo(() => {
    if (!doc || !selectedNodeId || selectedNodeId === slide.id) return null;
    const b = nodeBoundsInSlide(doc, slide.id, selectedNodeId);
    if (!b) return null;
    if (preview && preview.id === selectedNodeId) {
      if (preview.mode === 'move') {
        return { ...b, x: b.x + preview.dx, y: b.y + preview.dy };
      }
      return {
        ...b,
        width: Math.max(40, b.width + preview.dx),
        height: Math.max(24, b.height + preview.dy),
      };
    }
    return b;
  }, [doc, slide.id, selectedNodeId, preview]);

  const editingTextNode = useMemo(() => {
    if (!doc || !editingTextId) return null;
    const n = doc.get(editingTextId);
    return n?.type === 'text' ? (n as TextNode) : null;
  }, [doc, editingTextId]);

  const startDrag = (
    e: ReactPointerEvent,
    targetNode: Node,
    mode: 'move' | 'resize',
  ) => {
    if (readOnly) return;
    e.stopPropagation();
    onSelect(targetNode.id);
    if (editingTextId === targetNode.id) return;
    dragCleanupRef.current?.();

    const startX = e.clientX;
    const startY = e.clientY;
    const orig = {
      x: targetNode.x,
      y: targetNode.y,
      width: targetNode.width,
      height: targetNode.height,
    };

    const move = (ev: PointerEvent) => {
      const dx = Math.round((ev.clientX - startX) / scale);
      const dy = Math.round((ev.clientY - startY) / scale);
      setPreview({ id: targetNode.id, mode, dx, dy });
    };

    const cleanup = () => {
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', up);
      window.removeEventListener('pointercancel', cancel);
      dragCleanupRef.current = null;
      setPreview(null);
    };

    const cancel = () => cleanup();

    const up = (ev: PointerEvent) => {
      const dx = Math.round((ev.clientX - startX) / scale);
      const dy = Math.round((ev.clientY - startY) / scale);
      cleanup();
      if (dx === 0 && dy === 0) return;
      if (mode === 'move') {
        onUpdateNode(targetNode.id, { x: orig.x + dx, y: orig.y + dy });
      } else {
        onUpdateNode(targetNode.id, {
          width: Math.max(40, orig.width + dx),
          height: Math.max(24, orig.height + dy),
        });
      }
    };

    dragCleanupRef.current = cleanup;
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', up);
    window.addEventListener('pointercancel', cancel);
  };

  const handleStagePointerDown = (e: ReactPointerEvent<HTMLDivElement>) => {
    if (readOnly || !doc) return;
    const rect = e.currentTarget.getBoundingClientRect();
    const px = (e.clientX - rect.left) / scale;
    const py = (e.clientY - rect.top) / scale;
    const hit = findSlideNodeAt(doc, slide.id, px, py);
    if (!hit) {
      onSelect(null);
      onEditText(null);
      setInteractingEmbedId(null);
      return;
    }
    if (hit.id !== editingTextId) onEditText(null);
    startDrag(e, hit, 'move');
  };

  const handleStageDoubleClick = (e: React.MouseEvent<HTMLDivElement>) => {
    if (readOnly || !doc) return;
    const rect = e.currentTarget.getBoundingClientRect();
    const px = (e.clientX - rect.left) / scale;
    const py = (e.clientY - rect.top) / scale;
    const hit = findSlideNodeAt(doc, slide.id, px, py);
    if (!hit) return;
    onSelect(hit.id);
    if (hit.type === 'text') onEditText(hit.id);
    else if (hit.type === 'embed' && isSafeEmbedUrl(hit.url)) {
      setInteractingEmbedId(hit.id);
    }
  };

  const selectedNode = doc && selectedNodeId ? doc.get(selectedNodeId) ?? null : null;
  const stageW = Math.max(1, Math.round(slide.width * scale));
  const stageH = Math.max(1, Math.round(slide.height * scale));

  return (
    <div ref={wrapRef} className="flex size-full items-center justify-center">
      <div
        role="application"
        aria-label={slide.name}
        onPointerDown={handleStagePointerDown}
        onDoubleClick={handleStageDoubleClick}
        className="relative shrink-0 overflow-hidden shadow-xl"
        style={{
          width: stageW,
          height: stageH,
          backgroundColor: firstFillHex(slide, '#ffffff'),
        }}
      >
        {/* Full Canvas Renderer (@archa/render drawNode) */}
        <canvas
          ref={canvasRef}
          className="block size-full"
          style={{ width: stageW, height: stageH }}
        />

        {/* Safe live iframe overlays for embed nodes inside the slide */}
        {doc &&
          embeds.map((emb) => {
            const b = nodeBoundsInSlide(doc, slide.id, emb.id);
            if (!b) return null;
            const liveX =
              preview && preview.id === emb.id && preview.mode === 'move'
                ? b.x + preview.dx
                : b.x;
            const liveY =
              preview && preview.id === emb.id && preview.mode === 'move'
                ? b.y + preview.dy
                : b.y;
            const liveW =
              preview && preview.id === emb.id && preview.mode === 'resize'
                ? Math.max(40, b.width + preview.dx)
                : b.width;
            const liveH =
              preview && preview.id === emb.id && preview.mode === 'resize'
                ? Math.max(24, b.height + preview.dy)
                : b.height;
            const interacting = interactingEmbedId === emb.id;
            const safe = isSafeEmbedUrl(emb.url);
            return (
              <div
                key={emb.id}
                className="absolute origin-top-left overflow-hidden"
                style={{
                  left: liveX * scale,
                  top: liveY * scale,
                  width: liveW,
                  height: liveH,
                  transform: `scale(${scale})`,
                  borderRadius: emb.cornerRadius,
                  pointerEvents: interacting ? 'auto' : 'none',
                }}
                onPointerDown={interacting ? (ev) => ev.stopPropagation() : undefined}
              >
                {safe ? (
                  <iframe
                    src={emb.url}
                    title={emb.name}
                    sandbox="allow-scripts allow-forms"
                    referrerPolicy="no-referrer"
                    className="size-full border-0 bg-white"
                  />
                ) : (
                  <div className="flex size-full items-center justify-center bg-surface-muted p-4 text-center text-sm text-danger">
                    Blocked unsafe embed URL
                  </div>
                )}
              </div>
            );
          })}

        {/* Selection box + corner resize handle */}
        {!readOnly && selectedBounds && selectedNode && (
          <div
            className="pointer-events-none absolute ring-2 ring-accent"
            style={{
              left: selectedBounds.x * scale,
              top: selectedBounds.y * scale,
              width: Math.max(16, selectedBounds.width) * scale,
              height: Math.max(12, selectedBounds.height) * scale,
            }}
          >
            {selectedNode.type === 'embed' && isSafeEmbedUrl(selectedNode.url) && (
              <button
                type="button"
                onPointerDown={(e) => e.stopPropagation()}
                onClick={(e) => {
                  e.stopPropagation();
                  setInteractingEmbedId((cur) =>
                    cur === selectedNode.id ? null : selectedNode.id,
                  );
                }}
                className="pointer-events-auto absolute -top-7 left-0 rounded bg-accent px-2 py-0.5 text-[10px] font-medium text-white shadow"
              >
                {interactingEmbedId === selectedNode.id ? 'Done interacting' : 'Interact'}
              </button>
            )}
            <button
              type="button"
              aria-label="Resize element"
              title="Resize"
              onPointerDown={(e) => startDrag(e, selectedNode, 'resize')}
              className="pointer-events-auto absolute -bottom-1.5 -right-1.5 size-3 cursor-se-resize rounded-sm bg-accent shadow"
            />
          </div>
        )}

        {/* Inline text editor overlay */}
        {!readOnly && editingTextNode && selectedBounds && (
          <textarea
            ref={textRef}
            aria-label="Edit text"
            defaultValue={editingTextNode.text}
            onPointerDown={(e) => e.stopPropagation()}
            onKeyDown={(e) => {
              if (e.key === 'Escape') {
                e.stopPropagation();
                onEditText(null);
              }
            }}
            onBlur={(e) => {
              // Skip a no-op commit so a plain click-in/click-out adds no revision or undo entry.
              if (e.target.value !== editingTextNode.text) {
                onUpdateNode(editingTextNode.id, { text: e.target.value });
              }
              onEditText(null);
            }}
            className="absolute resize-none bg-white/90 outline-none ring-2 ring-accent"
            style={{
              left: selectedBounds.x * scale,
              top: selectedBounds.y * scale,
              width: Math.max(40, selectedBounds.width) * scale,
              height: Math.max(24, selectedBounds.height) * scale,
              fontSize: Math.max(10, editingTextNode.fontSize * scale),
              fontWeight: editingTextNode.fontWeight,
              fontFamily: editingTextNode.fontFamily,
              lineHeight: editingTextNode.lineHeight,
              textAlign: editingTextNode.textAlign,
              color: (() => {
                const f = editingTextNode.fills.find((p) => p.visible && p.type === 'solid');
                return f?.type === 'solid' ? colorToCss(f.color) : '#111827';
              })(),
            }}
          />
        )}
      </div>
    </div>
  );
}
