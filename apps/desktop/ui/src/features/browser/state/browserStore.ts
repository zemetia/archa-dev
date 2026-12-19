import { create } from 'zustand';

interface BrowserState {
  status: unknown;
  setStatus: (s: unknown) => void;
}

export const useBrowserStore = create<BrowserState>((set) => ({
  status: null,
  setStatus: (status) => set({ status }),
}));
