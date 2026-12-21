import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { AUTO_DISMISS_MS, useExportStore } from './exportStore';

describe('export toasts', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    useExportStore.setState({ jobs: [] });
  });
  afterEach(() => vi.useRealTimers());

  const ids = () => useExportStore.getState().jobs.map((j) => j.jobId);

  it('removes a finished export after the delay', () => {
    const { addJob, finishJob } = useExportStore.getState();
    addJob('a', 'PDF');
    finishJob('a', 'done', 'Saved');
    expect(ids()).toEqual(['a']);
    vi.advanceTimersByTime(AUTO_DISMISS_MS);
    expect(ids()).toEqual([]);
  });

  it('removes a cancelled export the same way', () => {
    const { addJob, finishJob } = useExportStore.getState();
    addJob('a', 'PDF');
    finishJob('a', 'cancelled', '');
    vi.advanceTimersByTime(AUTO_DISMISS_MS);
    expect(ids()).toEqual([]);
  });

  it('keeps a failed export until it is dismissed', () => {
    const { addJob, finishJob, dismissJob } = useExportStore.getState();
    addJob('a', 'PDF');
    finishJob('a', 'error', 'disk full');
    vi.advanceTimersByTime(AUTO_DISMISS_MS * 10);
    expect(ids()).toEqual(['a']);
    dismissJob('a');
    expect(ids()).toEqual([]);
  });
});
