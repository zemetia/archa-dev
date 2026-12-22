import type { Document } from '@archa/bindings';
import { useCallback, useEffect, useMemo, useState } from 'react';
import { useSelectedDocumentId } from '../../canvas'; // another feature: public entry only
import { slidesApi } from '../api/slidesApi';
import {
  duplicateSlideOps,
  makeNodeId,
  moveSlideOps,
  newSlideOps,
  nodesMap,
  pageRootId,
  resizeSlideOps,
  slideFrames,
  type SlideNode,
  type SlideOp,
  type SlideSize,
} from '../state/slidesModel';

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

/**
 * Editable slides state backed directly by the Tauri document model (`archa-api`).
 * Supports adding/reordering/duplicating/deleting/resizing slides, adding text/image/frame/embed
 * elements, editing properties in-place, and undo/redo.
 */
export function useSlides() {
  const documentId = useSelectedDocumentId();
  const [doc, setDoc] = useState<Document | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [activeSlideId, setActiveSlideId] = useState<string | null>(null);
  const [selectedNodeId, setSelectedNodeId] = useState<string | null>(null);

  const load = useCallback(async () => {
    if (!documentId) {
      setDoc(null);
      setError(null);
      return;
    }
    try {
      const loaded = await slidesApi.loadDocument(documentId);
      setDoc(loaded);
      setError(null);
    } catch (e) {
      setDoc(null);
      setError(message(e));
    }
  }, [documentId]);

  useEffect(() => {
    void load();
    return slidesApi.onDocumentsChanged((changedId) => {
      if (!documentId || changedId === documentId) void load();
    });
  }, [documentId, load]);

  const rootId = useMemo(() => (doc ? pageRootId(doc) : null), [doc]);
  const slides = useMemo(
    () => (doc && rootId ? slideFrames(doc, rootId) : []),
    [doc, rootId],
  );
  const activeSlide = useMemo(
    () => slides.find((s) => s.id === activeSlideId) ?? slides[0] ?? null,
    [slides, activeSlideId],
  );
  const allNodes = useMemo(() => (doc ? nodesMap(doc) : {}), [doc]);

  const runOps = useCallback(
    async (ops: SlideOp[]) => {
      if (!documentId || ops.length === 0) return false;
      try {
        await slidesApi.applyOps(documentId, ops);
        setError(null);
        await load();
        return true;
      } catch (e) {
        setError(message(e));
        return false;
      }
    },
    [documentId, load],
  );

  const addSlide = useCallback(
    async (at: number, size: SlideSize) => {
      if (!doc || !rootId) return;
      const r = newSlideOps(doc, rootId, at, size);
      if (await runOps(r.ops)) {
        setActiveSlideId(r.rootId);
        setSelectedNodeId(null);
      }
    },
    [doc, rootId, runOps],
  );

  const duplicateSlide = useCallback(
    async (id: string) => {
      if (!doc || !rootId) return;
      const r = duplicateSlideOps(doc, rootId, id);
      if (r && (await runOps(r.ops))) {
        setActiveSlideId(r.rootId);
        setSelectedNodeId(null);
      }
    },
    [doc, rootId, runOps],
  );

  const deleteSlide = useCallback(
    async (id: string) => {
      const idx = slides.findIndex((s) => s.id === id);
      if (await runOps([{ op: 'delete', id }])) {
        setActiveSlideId((slides[idx + 1] ?? slides[idx - 1])?.id ?? null);
        setSelectedNodeId(null);
      }
    },
    [slides, runOps],
  );

  const moveSlide = useCallback(
    async (id: string, to: number) => {
      if (!doc || !rootId) return;
      const ops = moveSlideOps(doc, rootId, id, to);
      if (ops.length) await runOps(ops);
    },
    [doc, rootId, runOps],
  );

  const resizeSlide = useCallback(
    async (slide: SlideNode, size: SlideSize) => {
      const ops = resizeSlideOps(slide, size);
      if (ops.length) await runOps(ops);
    },
    [runOps],
  );

  const addElement = useCallback(
    async (input: {
      type: string;
      name: string;
      x: number;
      y: number;
      width: number;
      height: number;
      visible?: boolean;
      [key: string]: unknown;
    }) => {
      if (!activeSlide) return null;
      const id = makeNodeId(input.type);
      const index = Array.isArray(activeSlide.children) ? activeSlide.children.length : 0;
      const node: SlideNode = {
        ...input,
        id,
        parentId: activeSlide.id,
        visible: input.visible ?? true,
      };
      if (await runOps([{ op: 'insert', node, parentId: activeSlide.id, index }])) {
        setSelectedNodeId(id);
        return id;
      }
      return null;
    },
    [activeSlide, runOps],
  );

  const updateNode = useCallback(
    async (id: string, patch: Record<string, unknown>) => {
      await runOps([{ op: 'update', id, patch }]);
    },
    [runOps],
  );

  const deleteNode = useCallback(
    async (id: string) => {
      if (await runOps([{ op: 'delete', id }])) {
        if (selectedNodeId === id) setSelectedNodeId(null);
      }
    },
    [runOps, selectedNodeId],
  );

  const undo = useCallback(async () => {
    if (!documentId) return;
    try {
      await slidesApi.undo(documentId);
      await load();
    } catch (e) {
      setError(message(e));
    }
  }, [documentId, load]);

  const redo = useCallback(async () => {
    if (!documentId) return;
    try {
      await slidesApi.redo(documentId);
      await load();
    } catch (e) {
      setError(message(e));
    }
  }, [documentId, load]);

  return {
    documentId,
    doc,
    allNodes,
    slides,
    activeSlide,
    activeSlideId: activeSlide?.id ?? null,
    setActiveSlideId,
    selectedNodeId,
    setSelectedNodeId,
    error,
    addSlide,
    duplicateSlide,
    deleteSlide,
    moveSlide,
    resizeSlide,
    addElement,
    updateNode,
    deleteNode,
    undo,
    redo,
  };
}
