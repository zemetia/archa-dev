import { create } from 'zustand';

/** Whether the (hidden) gesture diagnostics panel is open. Kept apart from the canvas store on purpose. */
export const useGestureDiag = create<{ open: boolean; toggle: () => void; close: () => void }>(
  (set) => ({
    open: false,
    toggle: () => set((s) => ({ open: !s.open })),
    close: () => set({ open: false }),
  }),
);
