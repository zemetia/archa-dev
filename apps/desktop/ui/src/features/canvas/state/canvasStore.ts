import type { DocumentSummary, Id } from '@archa/bindings';
import { create } from 'zustand';

interface CanvasState {
  documents: DocumentSummary[];
  error: string | null;
  /** The document other features (export, slides) act on. */
  selectedId: Id | null;
  set: (s: Partial<Pick<CanvasState, 'documents' | 'error' | 'selectedId'>>) => void;
}

export const useCanvasStore = create<CanvasState>((set) => ({
  documents: [],
  error: null,
  selectedId: null,
  set: (s) => set(s),
}));
