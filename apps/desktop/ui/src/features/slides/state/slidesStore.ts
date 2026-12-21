import type { PageRef } from '@archa/bindings';
import { create } from 'zustand';

interface SlidesState {
  slides: PageRef[];
  error: string | null;
  set: (s: Partial<Pick<SlidesState, 'slides' | 'error'>>) => void;
}

export const useSlidesStore = create<SlidesState>((set) => ({
  slides: [],
  error: null,
  set: (s) => set(s),
}));
