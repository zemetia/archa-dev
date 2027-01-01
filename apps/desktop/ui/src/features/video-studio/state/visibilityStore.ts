import { create } from 'zustand';

interface VisibilityState {
  open: boolean;
  setOpen: (open: boolean) => void;
}

const useVisibilityStore = create<VisibilityState>((set) => ({
  open: false,
  setOpen: (open) => set({ open }),
}));

export function useStudioOpen(): boolean {
  return useVisibilityStore((state) => state.open);
}

export function openVideoStudio(): void {
  useVisibilityStore.getState().setOpen(true);
}

export function closeVideoStudio(): void {
  useVisibilityStore.getState().setOpen(false);
}
