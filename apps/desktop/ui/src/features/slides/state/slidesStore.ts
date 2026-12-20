import type { Slide } from '@archa/bindings';
import { create } from 'zustand';

interface SlidesState {
  slides: Slide[];
  error: string | null;
  set: (s: Partial<Pick<SlidesState, 'slides' | 'error'>>) => void;
}

export const useSlidesStore = create<SlidesState>((set) => ({
  slides: [],
  error: null,
  set: (s) => set(s),
}));
