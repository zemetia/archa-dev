import { useCanvasStore } from '../state/canvasStore';

/** Public read-only view of the selection, re-exported by `index.ts` for other features. */
export function useSelectedDocumentId() {
  return useCanvasStore((s) => s.selectedId);
}
