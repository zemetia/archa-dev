import { create } from 'zustand';
import type { DocumentSummary } from '@archa/bindings';

interface CanvasState {
  documents: DocumentSummary[];
  error: string | null;
  set: (s: Partial<Pick<CanvasState, 'documents' | 'error'>>) => void;
}

export const useCanvasStore = create<CanvasState>((set) => ({
  documents: [],
  error: null,
  set: (s) => set(s),
}));
