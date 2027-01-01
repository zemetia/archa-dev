import { create } from 'zustand';

export interface SelectedKeyframe {
  readonly clipId: string;
  readonly property: string;
  readonly t: number;
}

export interface KeyframeSelectionState {
  selected: SelectedKeyframe | null;
  select: (kf: SelectedKeyframe | null) => void;
  clear: () => void;
}

export const useKeyframeSelectionStore = create<KeyframeSelectionState>((set) => ({
  selected: null,
  select: (selected) => set({ selected }),
  clear: () => set({ selected: null }),
}));
