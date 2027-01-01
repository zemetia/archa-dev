import { create } from 'zustand';
import { DEFAULT_ZOOM, MAX_ZOOM, MIN_ZOOM, ZOOM_STEP } from '../components/timeline/constants';
import { clamp, fitZoom } from '../components/timeline/geometry';

export interface TimelineViewState {
  pxPerSecond: number;
  snapEnabled: boolean;
  setZoom: (pxPerSecond: number) => void;
  zoomBy: (factor: number) => void;
  fitTo: (duration: number, viewportWidth: number) => void;
  toggleSnap: () => void;
  setSnap: (enabled: boolean) => void;
}

export const useTimelineViewStore = create<TimelineViewState>((set, get) => ({
  pxPerSecond: DEFAULT_ZOOM,
  snapEnabled: true,

  setZoom(pxPerSecond: number) {
    set({ pxPerSecond: clamp(pxPerSecond, MIN_ZOOM, MAX_ZOOM) });
  },

  zoomBy(factor: number) {
    const safeFactor = Number.isFinite(factor) && factor > 0 ? factor : ZOOM_STEP;
    set({ pxPerSecond: clamp(get().pxPerSecond * safeFactor, MIN_ZOOM, MAX_ZOOM) });
  },

  fitTo(duration: number, viewportWidth: number) {
    set({ pxPerSecond: fitZoom(duration, viewportWidth) });
  },

  toggleSnap() {
    set({ snapEnabled: !get().snapEnabled });
  },

  setSnap(enabled: boolean) {
    set({ snapEnabled: enabled });
  },
}));
