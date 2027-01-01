import { beforeEach, describe, expect, it } from 'vitest';
import { useTimelineViewStore } from './timelineViewStore';

describe('timelineViewStore', () => {
  beforeEach(() => {
    useTimelineViewStore.setState({ pxPerSecond: 80, snapEnabled: true });
  });

  it('clamps zoom to [10, 600]', () => {
    useTimelineViewStore.getState().setZoom(2);
    expect(useTimelineViewStore.getState().pxPerSecond).toBe(10);
    useTimelineViewStore.getState().setZoom(9999);
    expect(useTimelineViewStore.getState().pxPerSecond).toBe(600);
  });

  it('zooms by factor and fits to duration', () => {
    useTimelineViewStore.getState().zoomBy(2);
    expect(useTimelineViewStore.getState().pxPerSecond).toBe(160);
    useTimelineViewStore.getState().fitTo(10, 524);
    expect(useTimelineViewStore.getState().pxPerSecond).toBeCloseTo(50, 1);
  });

  it('toggles snap state', () => {
    expect(useTimelineViewStore.getState().snapEnabled).toBe(true);
    useTimelineViewStore.getState().toggleSnap();
    expect(useTimelineViewStore.getState().snapEnabled).toBe(false);
    useTimelineViewStore.getState().setSnap(true);
    expect(useTimelineViewStore.getState().snapEnabled).toBe(true);
  });
});
