import type { VideoProject, VideoSpec } from '@archa/bindings';
import { create } from 'zustand';
import { getVideo, saveVideo, setActiveVideo } from '../api/videoApi';
import { sanitizeAnimation } from '../engine/animation';
import {
  canRedo,
  canUndo,
  compositionDuration,
  createHistory,
  findClip,
  type History,
  pushHistory,
  redoHistory,
  undoHistory,
} from '../engine/clips';
import { clampPlayhead } from './playhead';
import { useKeyframeSelectionStore } from './keyframeSelectionStore';

export type StudioStatus = 'idle' | 'loading' | 'error';

export interface StudioState {
  project: VideoProject | null;
  playhead: number;
  playing: boolean;
  selectedShotId: string | null;
  /** The clip selected on the timeline (its scene's shot is `selectedShotId`). */
  selectedClipId: string | null;
  history: History<VideoProject> | null;
  canUndo: boolean;
  canRedo: boolean;
  dirty: boolean;
  /** A write to disk is running. */
  saving: boolean;
  /** When the project was last written (ms since epoch), null until the first write in this session. */
  lastSavedAt: number | null;
  status: StudioStatus;
  error: string | null;
  openProject: (id: string) => Promise<void>;
  applyExternal: (project: VideoProject) => void;
  /** Applies an edit; edits with the same `coalesceKey` within a second become one undo step (slider drags). */
  updateSpec: (fn: (spec: VideoSpec) => VideoSpec, opts?: { coalesceKey?: string }) => void;
  /** Writes a pending edit now and resolves when it is on disk (Save button, Ctrl+S). */
  saveNow: () => Promise<void>;
  undo: () => void;
  redo: () => void;
  selectClip: (id: string | null) => void;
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
  return compositionDuration(project.spec);
}

/** Scene code of shots that no longer exist goes away with them (the store refuses to save orphans). */
function pruneScenes(project: VideoProject): VideoProject {
  const ids = new Set(project.spec.shots.map((shot) => shot.id));
  const kept = Object.entries(project.scenes).filter(([id]) => ids.has(id));
  if (kept.length === Object.keys(project.scenes).length) return project;
  return { ...project, scenes: Object.fromEntries(kept) };
}

function resolveClipId(project: VideoProject, preferred: string | null): string | null {
  return preferred && findClip(project.spec, preferred) ? preferred : null;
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
  /** Writes `current`; an edit that lands during the write keeps the project dirty (and has its own save queued). */
  const write = async (current: VideoProject): Promise<void> => {
    set({ saving: true });
    try {
      await saveVideo(current);
      if (get().project?.spec.id !== current.spec.id) {
        set({ saving: false });
        return;
      }
      set({
        saving: false,
        dirty: get().project !== current,
        lastSavedAt: Date.now(),
        // A write that works again clears an earlier "Could not save".
        status: 'idle',
        error: null,
      });
    } catch (err: unknown) {
      set({ saving: false, status: 'error', error: errorMessage(err) });
    }
  };

  const scheduleSave = () => {
    clearSaveTimer();
    saveTimer = setTimeout(() => {
      saveTimer = null;
      const current = get().project;
      if (!current || !get().dirty) return;
      void write(current);
    }, SAVE_DEBOUNCE_MS);
  };

  /** Writes an edit that is still waiting for the debounce, so switching, closing or Save never drops it. */
  const flushPendingSave = async (): Promise<void> => {
    clearSaveTimer();
    const current = get().project;
    if (!current || !get().dirty) return;
    await write(current);
  };

  /** Selection and playhead that still make sense for `project`. */
  const view = (prev: StudioState, project: VideoProject) => ({
    project,
    playhead: clampPlayhead(prev.playhead, projectTotal(project)),
    selectedShotId: resolveShotId(project, prev.selectedShotId),
    selectedClipId: resolveClipId(project, prev.selectedClipId),
  });

  const stepHistory = (history: History<VideoProject>) => {
    const prev = get();
    if (history === prev.history) return;
    set({
      ...view(prev, history.present),
      history,
      canUndo: canUndo(history),
      canRedo: canRedo(history),
      dirty: true,
      error: null,
    });
    scheduleSave();
  };

  return {
    project: null,
    playhead: 0,
    playing: false,
    selectedShotId: null,
    selectedClipId: null,
    history: null,
    canUndo: false,
    canRedo: false,
    dirty: false,
    saving: false,
    lastSavedAt: null,
    status: 'idle',
    error: null,

    async openProject(id: string) {
      set({ status: 'loading', error: null });
      try {
        await flushPendingSave();
        const project = await getVideo(id);
        await setActiveVideo(id);
        set({
          project,
          playhead: 0,
          playing: false,
          selectedShotId: resolveShotId(project, null),
          selectedClipId: null,
          history: createHistory(project),
          canUndo: false,
          canRedo: false,
          dirty: false,
          saving: false,
          lastSavedAt: null,
          status: 'idle',
          error: null,
        });
      } catch (err: unknown) {
        set({ status: 'error', error: errorMessage(err) });
      }
    },

    applyExternal(project: VideoProject) {
      const prev = get();
      const sameProject = prev.project?.spec.id === project.spec.id;
      // A refresh event for what is already open (e.g. an export request) must not wipe the undo history.
      if (sameProject && !prev.dirty && JSON.stringify(prev.project) === JSON.stringify(project)) {
        return;
      }
      clearSaveTimer();
      const total = projectTotal(project);
      const history =
        sameProject && prev.history ? pushHistory(prev.history, project) : createHistory(project);
      set({
        project,
        playhead: sameProject ? clampPlayhead(prev.playhead, total) : 0,
        playing: sameProject ? prev.playing : false,
        selectedShotId: resolveShotId(project, sameProject ? prev.selectedShotId : null),
        selectedClipId: resolveClipId(project, sameProject ? prev.selectedClipId : null),
        // An edit by the agent is one undo step of the same project (ADR-0012); another project starts a new history.
        history,
        canUndo: canUndo(history),
        canRedo: canRedo(history),
        dirty: false,
        status: 'idle',
        error: null,
      });
    },

    updateSpec(fn: (spec: VideoSpec) => VideoSpec, opts?: { coalesceKey?: string }) {
      const prev = get();
      if (!prev.project) return;
      const rawNext = fn(prev.project.spec);
      if (rawNext === prev.project.spec) return;
      const nextSpec = sanitizeAnimation(rawNext);
      const nextProject = pruneScenes({ ...prev.project, spec: nextSpec });
      const history = pushHistory(prev.history ?? createHistory(prev.project), nextProject, {
        key: opts?.coalesceKey,
      });
      set({
        ...view(prev, nextProject),
        history,
        canUndo: canUndo(history),
        canRedo: canRedo(history),
        dirty: true,
        error: null,
      });
      scheduleSave();
    },

    async saveNow() {
      await flushPendingSave();
      // Nothing was waiting: say "saved" anyway, the project is on disk.
      if (get().project && !get().dirty && !get().error) set({ lastSavedAt: Date.now() });
    },

    undo() {
      const prev = get();
      if (!prev.history) return;
      stepHistory(undoHistory(prev.history));
    },

    redo() {
      const prev = get();
      if (!prev.history) return;
      stepHistory(redoHistory(prev.history));
    },

    selectClip(id: string | null) {
      const { project, selectedClipId } = get();
      const found = project && id ? findClip(project.spec, id) : null;
      const nextClipId = found ? id : null;
      if (nextClipId !== selectedClipId) {
        useKeyframeSelectionStore.getState().clear();
      }
      const shotId = found?.clip.kind === 'scene' ? (found.clip.shotId ?? null) : null;
      set((s) => ({
        selectedClipId: nextClipId,
        selectedShotId: shotId ?? s.selectedShotId,
      }));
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
      useKeyframeSelectionStore.getState().clear();
      void flushPendingSave();
      void setActiveVideo(null).catch(() => {});
      set({
        project: null,
        playhead: 0,
        playing: false,
        selectedShotId: null,
        selectedClipId: null,
        history: null,
        canUndo: false,
        canRedo: false,
        dirty: false,
        saving: false,
        lastSavedAt: null,
        status: 'idle',
        error: null,
      });
    },
  };
});
