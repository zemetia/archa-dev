import type { VideoProject } from '@archa/bindings';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const apiMocks = vi.hoisted(() => ({
  getVideo: vi.fn<(id: string) => Promise<VideoProject>>(),
  saveVideo: vi.fn<(project: VideoProject) => Promise<void>>(),
  setActiveVideo: vi.fn<(id: string | null) => Promise<void>>(),
}));

vi.mock('../api/videoApi', () => ({
  getVideo: apiMocks.getVideo,
  saveVideo: apiMocks.saveVideo,
  setActiveVideo: apiMocks.setActiveVideo,
}));

vi.mock('../engine/timeline', () => ({
  totalDuration: (shots: Array<{ duration: number }>) =>
    shots.reduce((sum, shot) => sum + shot.duration, 0),
}));

import { useStudioStore } from './studioStore';

function makeProject(id = 'p1'): VideoProject {
  return {
    spec: {
      id,
      name: 'Demo',
      prompt: 'test',
      aspect: { width: 16, height: 9 },
      fps: 30,
      resolution: 1080,
      style: '3d',
      version: 2,
      tracks: [],
      shots: [
        {
          id: 's1',
          title: 'One',
          description: '',
          duration: 3,
          camera: { preset: 'dolly-in', speed: 1, distance: 1, easing: 'easeInOut', extra: {} },
          params: [],
          assets: [],
        },
        {
          id: 's2',
          title: 'Two',
          description: '',
          duration: 5,
          camera: { preset: 'orbit', speed: 1, distance: 1, easing: 'easeInOut', extra: {} },
          params: [],
          assets: [],
        },
      ],
    },
    scenes: { s1: '', s2: '' },
  };
}

describe('useStudioStore', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    apiMocks.getVideo.mockReset();
    apiMocks.saveVideo.mockReset().mockResolvedValue(undefined);
    apiMocks.setActiveVideo.mockReset().mockResolvedValue(undefined);
    useStudioStore.getState().closeProject();
    apiMocks.setActiveVideo.mockClear();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it('opens a project and sets it active', async () => {
    const project = makeProject();
    apiMocks.getVideo.mockResolvedValue(project);

    await useStudioStore.getState().openProject('p1');

    const state = useStudioStore.getState();
    expect(apiMocks.getVideo).toHaveBeenCalledWith('p1');
    expect(apiMocks.setActiveVideo).toHaveBeenCalledWith('p1');
    expect(state.project).toEqual(project);
    expect(state.selectedShotId).toBe('s1');
    expect(state.playhead).toBe(0);
    expect(state.dirty).toBe(false);
    expect(state.status).toBe('idle');
  });

  it('keeps playhead and selection on applyExternal for the same project', () => {
    const initial = makeProject();
    useStudioStore.getState().applyExternal(initial);
    useStudioStore.getState().seek(4);
    useStudioStore.getState().selectShot('s2');

    const updated = makeProject();
    updated.spec.name = 'Updated';
    useStudioStore.getState().applyExternal(updated);

    const state = useStudioStore.getState();
    expect(state.project?.spec.name).toBe('Updated');
    expect(state.playhead).toBe(4);
    expect(state.selectedShotId).toBe('s2');
    expect(state.dirty).toBe(false);
  });

  it('clamps playhead and falls back selection when external update shrinks shots', () => {
    useStudioStore.getState().applyExternal(makeProject());
    useStudioStore.getState().seek(7);
    useStudioStore.getState().selectShot('s2');

    const shorter = makeProject();
    shorter.spec.shots = shorter.spec.shots.slice(0, 1);
    useStudioStore.getState().applyExternal(shorter);

    expect(useStudioStore.getState().playhead).toBe(3);
    expect(useStudioStore.getState().selectedShotId).toBe('s1');
  });

  it('debounces saves on updateSpec', async () => {
    useStudioStore.getState().applyExternal(makeProject());

    useStudioStore.getState().updateSpec((spec) => ({ ...spec, fps: 24 }));
    useStudioStore.getState().updateSpec((spec) => ({ ...spec, fps: 60 }));

    expect(useStudioStore.getState().dirty).toBe(true);
    expect(apiMocks.saveVideo).not.toHaveBeenCalled();

    await vi.advanceTimersByTimeAsync(400);

    expect(apiMocks.saveVideo).toHaveBeenCalledTimes(1);
    expect(apiMocks.saveVideo.mock.calls[0]?.[0].spec.fps).toBe(60);
    expect(useStudioStore.getState().dirty).toBe(false);
  });

  it('handles play, pause, togglePlay and seek clamping', () => {
    useStudioStore.getState().applyExternal(makeProject());
    useStudioStore.getState().seek(99);
    expect(useStudioStore.getState().playhead).toBe(8);

    useStudioStore.getState().play();
    expect(useStudioStore.getState().playing).toBe(true);
    expect(useStudioStore.getState().playhead).toBe(0);

    useStudioStore.getState().togglePlay();
    expect(useStudioStore.getState().playing).toBe(false);
  });
});
