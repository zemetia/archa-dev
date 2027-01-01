import type { VideoProject, VideoSnapshot } from '@archa/bindings';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const apiMocks = vi.hoisted(() => ({
  getVideoSnapshot: vi.fn<(id: string) => Promise<VideoSnapshot>>(),
  saveVideoIf: vi.fn<(project: VideoProject, baseRevision: string) => Promise<string>>(),
  setActiveVideo: vi.fn<(id: string | null) => Promise<void>>(),
}));

vi.mock('../api/videoApi', () => ({
  getVideoSnapshot: apiMocks.getVideoSnapshot,
  saveVideoIf: apiMocks.saveVideoIf,
  isSaveConflict: (err: unknown) => (err as { code?: string } | null)?.code === 'conflict',
  setActiveVideo: apiMocks.setActiveVideo,
}));

vi.mock('../engine/timeline', () => ({
  totalDuration: (shots: Array<{ duration: number }>) =>
    shots.reduce((sum, shot) => sum + shot.duration, 0),
}));

import { removeClip, splitClip } from '../engine/clips';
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
    apiMocks.getVideoSnapshot.mockReset();
    apiMocks.saveVideoIf.mockReset().mockResolvedValue('r-saved');
    apiMocks.setActiveVideo.mockReset().mockResolvedValue(undefined);
    useStudioStore.getState().closeProject();
    apiMocks.setActiveVideo.mockClear();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it('opens a project and sets it active', async () => {
    const project = makeProject();
    apiMocks.getVideoSnapshot.mockResolvedValue({ project, revision: 'r1' });

    await useStudioStore.getState().openProject('p1');

    const state = useStudioStore.getState();
    expect(apiMocks.getVideoSnapshot).toHaveBeenCalledWith('p1');
    expect(state.revision).toBe('r1');
    expect(apiMocks.setActiveVideo).toHaveBeenCalledWith('p1');
    expect(state.project).toEqual(project);
    expect(state.selectedShotId).toBe('s1');
    expect(state.playhead).toBe(0);
    expect(state.dirty).toBe(false);
    expect(state.status).toBe('idle');
  });

  it('keeps playhead and selection on applyExternal for the same project', () => {
    const initial = makeProject();
    useStudioStore.getState().applyExternal(initial, 'r0');
    useStudioStore.getState().seek(4);
    useStudioStore.getState().selectShot('s2');

    const updated = makeProject();
    updated.spec.name = 'Updated';
    useStudioStore.getState().applyExternal(updated, 'r0');

    const state = useStudioStore.getState();
    expect(state.project?.spec.name).toBe('Updated');
    expect(state.playhead).toBe(4);
    expect(state.selectedShotId).toBe('s2');
    expect(state.dirty).toBe(false);
  });

  it('clamps playhead and falls back selection when external update shrinks shots', () => {
    useStudioStore.getState().applyExternal(makeProject(), 'r0');
    useStudioStore.getState().seek(7);
    useStudioStore.getState().selectShot('s2');

    const shorter = makeProject();
    shorter.spec.shots = shorter.spec.shots.slice(0, 1);
    useStudioStore.getState().applyExternal(shorter, 'r0');

    expect(useStudioStore.getState().playhead).toBe(3);
    expect(useStudioStore.getState().selectedShotId).toBe('s1');
  });

  it('debounces saves on updateSpec', async () => {
    useStudioStore.getState().applyExternal(makeProject(), 'r0');

    useStudioStore.getState().updateSpec((spec) => ({ ...spec, fps: 24 }));
    useStudioStore.getState().updateSpec((spec) => ({ ...spec, fps: 60 }));

    expect(useStudioStore.getState().dirty).toBe(true);
    expect(apiMocks.saveVideoIf).not.toHaveBeenCalled();

    await vi.advanceTimersByTimeAsync(400);

    expect(apiMocks.saveVideoIf).toHaveBeenCalledTimes(1);
    expect(apiMocks.saveVideoIf.mock.calls[0]?.[0].spec.fps).toBe(60);
    expect(useStudioStore.getState().dirty).toBe(false);
  });

  it('handles play, pause, togglePlay and seek clamping', () => {
    useStudioStore.getState().applyExternal(makeProject(), 'r0');
    useStudioStore.getState().seek(99);
    expect(useStudioStore.getState().playhead).toBe(8);

    useStudioStore.getState().play();
    expect(useStudioStore.getState().playing).toBe(true);
    expect(useStudioStore.getState().playhead).toBe(0);

    useStudioStore.getState().togglePlay();
    expect(useStudioStore.getState().playing).toBe(false);
  });

  it('saves a pending edit before the project is closed', async () => {
    useStudioStore.getState().applyExternal(makeProject(), 'r0');
    useStudioStore.getState().updateSpec((spec) => ({ ...spec, fps: 24 }));
    expect(apiMocks.saveVideoIf).not.toHaveBeenCalled();
    useStudioStore.getState().closeProject();
    await vi.advanceTimersByTimeAsync(0);
    expect(apiMocks.saveVideoIf).toHaveBeenCalledTimes(1);
    expect(apiMocks.saveVideoIf.mock.calls[0]?.[0].spec.fps).toBe(24);
  });

  it('clears "could not save" once a later write works', async () => {
    useStudioStore.getState().applyExternal(makeProject(), 'r0');
    apiMocks.saveVideoIf.mockRejectedValueOnce(new Error('disk full'));
    useStudioStore.getState().updateSpec((spec) => ({ ...spec, fps: 24 }));
    await useStudioStore.getState().saveNow();
    expect(useStudioStore.getState().status).toBe('error');
    useStudioStore.getState().updateSpec((spec) => ({ ...spec, fps: 60 }));
    await useStudioStore.getState().saveNow();
    expect(useStudioStore.getState().status).toBe('idle');
    expect(useStudioStore.getState().error).toBeNull();
  });

  describe('timeline history', () => {
    function withTimeline(): VideoProject {
      const project = makeProject();
      project.spec.tracks = [
        {
          id: 't1',
          name: 'Scenes',
          hidden: false,
          clips: [
            {
              id: 'c-s1',
              kind: 'scene',
              name: 'One',
              start: 0,
              duration: 3,
              trimIn: 0,
              shotId: 's1',
              layout: { x: 0.5, y: 0.5, scale: 1, rotation: 0, opacity: 1 },
            },
            {
              id: 'c-s2',
              kind: 'scene',
              name: 'Two',
              start: 3,
              duration: 5,
              trimIn: 0,
              shotId: 's2',
              layout: { x: 0.5, y: 0.5, scale: 1, rotation: 0, opacity: 1 },
            },
          ],
        },
      ];
      return project;
    }

    it('undoes and redoes an edit, and saves after each step', async () => {
      useStudioStore.getState().applyExternal(withTimeline(), 'r0');
      useStudioStore.getState().updateSpec((spec) => splitClip(spec, 'c-s2', 5));
      expect(useStudioStore.getState().project?.spec.tracks[0]?.clips).toHaveLength(3);
      expect(useStudioStore.getState().canUndo).toBe(true);

      useStudioStore.getState().undo();
      expect(useStudioStore.getState().project?.spec.tracks[0]?.clips).toHaveLength(2);
      expect(useStudioStore.getState().canRedo).toBe(true);

      useStudioStore.getState().redo();
      expect(useStudioStore.getState().project?.spec.tracks[0]?.clips).toHaveLength(3);
      await vi.advanceTimersByTimeAsync(400);
      expect(apiMocks.saveVideoIf).toHaveBeenCalledTimes(1);
    });

    it('drops the scene code of a deleted shot and brings it back on undo', () => {
      useStudioStore.getState().applyExternal(withTimeline(), 'r0');
      useStudioStore.getState().updateSpec((spec) => removeClip(spec, 'c-s2'));
      expect(Object.keys(useStudioStore.getState().project?.scenes ?? {})).toEqual(['s1']);

      useStudioStore.getState().undo();
      expect(Object.keys(useStudioStore.getState().project?.scenes ?? {}).sort()).toEqual([
        's1',
        's2',
      ]);
    });

    it('merges edits with the same coalesce key into one undo step', () => {
      useStudioStore.getState().applyExternal(withTimeline(), 'r0');
      for (const fps of [24, 60, 30]) {
        useStudioStore.getState().updateSpec((spec) => ({ ...spec, fps }), { coalesceKey: 'fps' });
      }
      useStudioStore.getState().undo();
      expect(useStudioStore.getState().project?.spec.fps).toBe(30);
      expect(useStudioStore.getState().canUndo).toBe(false);
    });

    it('drops invalid transitions via sanitizeAnimation on updateSpec', () => {
      const project = withTimeline();
      project.spec.transitions = [
        { id: 'tr-1', from: 'c-s1', to: 'c-s2', kind: 'crossfade', duration: 0.8, easing: '' },
      ];
      useStudioStore.getState().applyExternal(project, 'r0');
      expect(useStudioStore.getState().project?.spec.transitions).toHaveLength(1);

      // Move c-s2 away without going through moveClip so updateSpec's sanitize catches it.
      useStudioStore.getState().updateSpec((spec) => ({
        ...spec,
        tracks: spec.tracks.map((tr) => ({
          ...tr,
          clips: tr.clips.map((c) => (c.id === 'c-s2' ? { ...c, start: 10 } : c)),
        })),
      }));

      expect(useStudioStore.getState().project?.spec.transitions).toBeUndefined();
    });

    it('makes an edit by the agent one undo step, and undo saves the older project', async () => {
      useStudioStore.getState().applyExternal(withTimeline(), 'r0');
      expect(useStudioStore.getState().canUndo).toBe(false);
      const edited = withTimeline();
      edited.spec.name = 'Agent title';
      useStudioStore.getState().applyExternal(edited, 'r0');
      expect(useStudioStore.getState().project?.spec.name).toBe('Agent title');
      expect(useStudioStore.getState().canUndo).toBe(true);
      expect(useStudioStore.getState().dirty).toBe(false); // Rust saved it already

      useStudioStore.getState().undo();
      expect(useStudioStore.getState().project?.spec.name).not.toBe('Agent title');
      await vi.advanceTimersByTimeAsync(400);
      expect(apiMocks.saveVideoIf.mock.calls.at(-1)?.[0].spec.name).not.toBe('Agent title');
      useStudioStore.getState().redo();
      expect(useStudioStore.getState().project?.spec.name).toBe('Agent title');
    });

    it('starts a fresh history when another project is refreshed', () => {
      useStudioStore.getState().applyExternal(withTimeline(), 'r0');
      useStudioStore.getState().updateSpec((spec) => ({ ...spec, fps: 24 }));
      const other = withTimeline();
      other.spec.id = 'other';
      useStudioStore.getState().applyExternal(other, 'r0');
      expect(useStudioStore.getState().canUndo).toBe(false);
    });

    it('keeps the history when the agent refreshes an unchanged project', async () => {
      useStudioStore.getState().applyExternal(withTimeline(), 'r0');
      useStudioStore.getState().updateSpec((spec) => ({ ...spec, fps: 24 }));
      await vi.advanceTimersByTimeAsync(400); // saved: nothing pending
      const open = useStudioStore.getState().project;
      if (!open) throw new Error('no project');
      useStudioStore.getState().applyExternal(structuredClone(open), 'r0');
      expect(useStudioStore.getState().canUndo).toBe(true);
    });
  });
  describe('saving over an agent edit', () => {
    const conflict = () =>
      Object.assign(new Error('changed since it was opened'), { code: 'conflict' });

    it('names the revision it started from and moves on to the one the save returns', async () => {
      useStudioStore.getState().applyExternal(makeProject(), 'r0');
      useStudioStore.getState().updateSpec((spec) => ({ ...spec, fps: 24 }));
      await useStudioStore.getState().saveNow();
      useStudioStore.getState().updateSpec((spec) => ({ ...spec, fps: 60 }));
      await useStudioStore.getState().saveNow();

      expect(apiMocks.saveVideoIf.mock.calls.map((c) => c[1])).toEqual(['r0', 'r-saved']);
      expect(useStudioStore.getState().revision).toBe('r-saved');
    });

    it('a refused save reloads, keeps the agent edit and the studio edit, and saves the merge', async () => {
      useStudioStore.getState().applyExternal(makeProject(), 'r0');
      const agent = makeProject();
      agent.spec.name = 'Named by the agent';
      apiMocks.saveVideoIf.mockRejectedValueOnce(conflict()).mockResolvedValueOnce('r2');
      apiMocks.getVideoSnapshot.mockResolvedValue({ project: agent, revision: 'r1' });

      useStudioStore.getState().updateSpec((spec) => ({ ...spec, fps: 24 }));
      await useStudioStore.getState().saveNow();

      const saved = apiMocks.saveVideoIf.mock.calls[1];
      expect(saved?.[1]).toBe('r1');
      expect(saved?.[0].spec.name).toBe('Named by the agent');
      expect(saved?.[0].spec.fps).toBe(24);
      const state = useStudioStore.getState();
      expect(state.project?.spec.name).toBe('Named by the agent');
      expect(state.dirty).toBe(false);
      expect(state.revision).toBe('r2');
      expect(state.status).toBe('idle');
      expect(state.notice).toMatch(/both were kept/);
    });

    it('an agent edit that arrives with unsaved studio changes is merged, not dropped', async () => {
      useStudioStore.getState().applyExternal(makeProject(), 'r0');
      useStudioStore.getState().updateSpec((spec) => ({ ...spec, fps: 24 }));

      const agent = makeProject();
      agent.spec.name = 'Named by the agent';
      useStudioStore.getState().applyExternal(agent, 'r1');

      let state = useStudioStore.getState();
      expect(state.project?.spec.fps).toBe(24);
      expect(state.project?.spec.name).toBe('Named by the agent');
      expect(state.dirty).toBe(true);
      expect(state.notice).not.toBeNull();

      await vi.advanceTimersByTimeAsync(400);
      expect(apiMocks.saveVideoIf).toHaveBeenCalledTimes(1);
      expect(apiMocks.saveVideoIf.mock.calls[0]?.[1]).toBe('r1');
      state = useStudioStore.getState();
      expect(state.dirty).toBe(false);
    });

    it('on a clash the agent value wins, the notice counts it, and Undo goes back to the studio version', () => {
      useStudioStore.getState().applyExternal(makeProject(), 'r0');
      useStudioStore.getState().updateSpec((spec) => ({ ...spec, name: 'Studio name' }));

      const agent = makeProject();
      agent.spec.name = 'Agent name';
      useStudioStore.getState().applyExternal(agent, 'r1');

      expect(useStudioStore.getState().project?.spec.name).toBe('Agent name');
      expect(useStudioStore.getState().dirty).toBe(false);
      expect(useStudioStore.getState().notice).toMatch(/One of your changes clashed/);

      useStudioStore.getState().undo();
      expect(useStudioStore.getState().project?.spec.name).toBe('Studio name');
      useStudioStore.getState().dismissNotice();
      expect(useStudioStore.getState().notice).toBeNull();
    });

    it('a refresh with nothing new keeps the unsaved edit and says nothing', () => {
      const open = makeProject();
      useStudioStore.getState().applyExternal(open, 'r0');
      useStudioStore.getState().updateSpec((spec) => ({ ...spec, fps: 24 }));
      useStudioStore.getState().applyExternal(structuredClone(open), 'r0');

      expect(useStudioStore.getState().project?.spec.fps).toBe(24);
      expect(useStudioStore.getState().dirty).toBe(true);
      expect(useStudioStore.getState().notice).toBeNull();
    });

    it('closing with an unsaved edit still merges an agent edit before writing', async () => {
      useStudioStore.getState().applyExternal(makeProject(), 'r0');
      useStudioStore.getState().updateSpec((spec) => ({ ...spec, fps: 24 }));
      const agent = makeProject();
      agent.spec.name = 'Named by the agent';
      apiMocks.saveVideoIf.mockRejectedValueOnce(conflict()).mockResolvedValueOnce('r2');
      apiMocks.getVideoSnapshot.mockResolvedValue({ project: agent, revision: 'r1' });

      useStudioStore.getState().closeProject();
      await vi.advanceTimersByTimeAsync(0);

      const last = apiMocks.saveVideoIf.mock.calls.at(-1);
      expect(last?.[1]).toBe('r1');
      expect(last?.[0].spec.name).toBe('Named by the agent');
      expect(last?.[0].spec.fps).toBe(24);
    });
  });
});
