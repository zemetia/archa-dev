import type { VideoProject, VideoSpec } from '@archa/bindings';
import { create } from 'zustand';
import { getVideo, saveVideo, setActiveVideo } from '../api/videoApi';
import { totalDuration } from '../engine/timeline';
import { clampPlayhead } from './playhead';

export type StudioStatus = 'idle' | 'loading' | 'error';

export interface StudioState {
  project: VideoProject | null;
  playhead: number;
  playing: boolean;
  selectedShotId: string | null;
  dirty: boolean;
  status: StudioStatus;
  error: string | null;
  openProject: (id: string) => Promise<void>;
  applyExternal: (project: VideoProject) => void;
  updateSpec: (fn: (spec: VideoSpec) => VideoSpec) => void;
  play: () => void;
  pause: () => void;
  seek: (t: number) => void;
  togglePlay: () => void;
  selectShot: (id: string | null) => void;
  closeProject: () => void;
}

const SAVE_DEBOUNCE_MS = 400;
let saveTimer: ReturnType<typeof setTimeout> | null = null;

function clearSaveTimer(): void {
  if (saveTimer !== null) {
    clearTimeout(saveTimer);
    saveTimer = null;
  }
}

function projectTotal(project: VideoProject | null): number {
  if (!project) return 0;
  return totalDuration(project.spec.shots);
}

function resolveShotId(project: VideoProject, preferred: string | null): string | null {
  if (preferred && project.spec.shots.some((shot) => shot.id === preferred)) {
    return preferred;
  }
  return project.spec.shots[0]?.id ?? null;
}

function errorMessage(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

export const useStudioStore = create<StudioState>((set, get) => {
  const scheduleSave = () => {
    clearSaveTimer();
    saveTimer = setTimeout(() => {
      saveTimer = null;
      const current = get().project;
      if (!current || !get().dirty) return;
      void saveVideo(current).then(
        () => {
          if (get().project?.spec.id === current.spec.id) {
            set({ dirty: false, error: null });
          }
        },
        (err: unknown) => {
          set({ status: 'error', error: errorMessage(err) });
        },
      );
    }, SAVE_DEBOUNCE_MS);
  };

  return {
    project: null,
    playhead: 0,
    playing: false,
    selectedShotId: null,
    dirty: false,
    status: 'idle',
    error: null,

    async openProject(id: string) {
      clearSaveTimer();
      set({ status: 'loading', error: null });
      try {
        const project = await getVideo(id);
        await setActiveVideo(id);
        set({
          project,
          playhead: 0,
          playing: false,
          selectedShotId: resolveShotId(project, null),
          dirty: false,
          status: 'idle',
          error: null,
        });
      } catch (err: unknown) {
        set({ status: 'error', error: errorMessage(err) });
      }
    },

    applyExternal(project: VideoProject) {
      clearSaveTimer();
      const prev = get();
      const sameProject = prev.project?.spec.id === project.spec.id;
      const total = projectTotal(project);
      set({
        project,
        playhead: sameProject ? clampPlayhead(prev.playhead, total) : 0,
        playing: sameProject ? prev.playing : false,
        selectedShotId: resolveShotId(project, sameProject ? prev.selectedShotId : null),
        dirty: false,
        status: 'idle',
        error: null,
      });
    },

    updateSpec(fn: (spec: VideoSpec) => VideoSpec) {
      const prev = get();
      if (!prev.project) return;
      const nextSpec = fn(prev.project.spec);
      if (nextSpec === prev.project.spec) return;
      const nextProject: VideoProject = { ...prev.project, spec: nextSpec };
      const total = projectTotal(nextProject);
      set({
        project: nextProject,
        playhead: clampPlayhead(prev.playhead, total),
        selectedShotId: resolveShotId(nextProject, prev.selectedShotId),
        dirty: true,
        error: null,
      });
      scheduleSave();
    },

    play() {
      const { project, playhead } = get();
      const total = projectTotal(project);
      if (total <= 0) return;
      set({
        playing: true,
        playhead: playhead >= total ? 0 : playhead,
      });
    },

    pause() {
      set({ playing: false });
    },

    seek(t: number) {
      const total = projectTotal(get().project);
      set({ playhead: clampPlayhead(t, total) });
    },

    togglePlay() {
      if (get().playing) {
        get().pause();
      } else {
        get().play();
      }
    },

    selectShot(id: string | null) {
      set({ selectedShotId: id });
    },

    closeProject() {
      clearSaveTimer();
      void setActiveVideo(null).catch(() => {});
      set({
        project: null,
        playhead: 0,
        playing: false,
        selectedShotId: null,
        dirty: false,
        status: 'idle',
        error: null,
      });
    },
  };
});
