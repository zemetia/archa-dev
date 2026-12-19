import { create } from 'zustand';
import type { Slide } from '@archa/bindings';

interface SlidesState {
  slides: Slide[];
  setSlides: (slides: Slide[]) => void;
}

export const useSlidesStore = create<SlidesState>((set) => ({
  slides: [],
  setSlides: (slides) => set({ slides }),
}));
