import type { VideoProject, VideoSpec } from '@archa/bindings';
import { create } from 'zustand';
import { getVideoSnapshot, isSaveConflict, saveVideoIf, setActiveVideo } from '../api/videoApi';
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
import { reconcile } from './reconcile';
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
  /** Disk revision the studio's copy is based on; every save names it (a changed one is refused). */
  revision: string | null;
  /** The project as last read from or written to disk at `revision` (the base of a merge). */
  synced: VideoProject | null;
  /** Said once after an agent edit was merged into unsaved studio changes. */
  notice: string | null;
  openProject: (id: string) => Promise<void>;
  /** What is on disk now (an agent edit): merged with unsaved studio changes, never dropping them silently. */
  applyExternal: (project: VideoProject, revision: string) => void;
  dismissNotice: () => void;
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
  /** Folds a disk snapshot into the open project (see `reconcile`); queues a save when studio changes survive. */
  const absorb = (project: VideoProject, revision: string) => {
    const prev = get();
    const sameProject = prev.project?.spec.id === project.spec.id;
    if (!sameProject || !prev.project) {
      clearSaveTimer();
      const history = createHistory(project);
      set({
        project,
        playhead: 0,
        playing: false,
        selectedShotId: resolveShotId(project, null),
        selectedClipId: null,
        history,
        canUndo: false,
        canRedo: false,
        dirty: false,
        revision,
        synced: project,
        notice: null,
        status: 'idle',
        error: null,
      });
      return;
    }
    const next = reconcile(prev.synced, prev.project, prev.dirty, project);
    const merged = next.project === prev.project ? next.project : pruneScenes(next.project);
    // A refresh that changes nothing (e.g. an export request) keeps the undo history as it is.
    const changed = JSON.stringify(merged) !== JSON.stringify(prev.project);
    const history =
      changed && prev.history
        ? pushHistory(prev.history, merged)
        : (prev.history ?? createHistory(merged));
    if (!next.dirty) clearSaveTimer();
    set({
      ...(changed ? view(prev, merged) : {}),
      history,
      canUndo: canUndo(history),
      canRedo: canRedo(history),
      dirty: next.dirty,
      revision,
      synced: project,
      notice: next.notice ?? prev.notice,
      status: 'idle',
      error: null,
    });
    if (next.dirty) scheduleSave();
  };

  /** One save of the open project against its revision. A refused save (the agent saved in between) reloads,
   * merges and tries again, so the agent's edit is never overwritten. */
  const writeOnce = async (): Promise<void> => {
    for (let attempt = 0; attempt < 3; attempt += 1) {
      const { project: current, dirty, revision } = get();
      if (!current || !dirty || revision === null) return;
      const id = current.spec.id;
      set({ saving: true });
      try {
        const next = await saveVideoIf(current, revision);
        if (get().project?.spec.id !== id) {
          set({ saving: false });
          return;
        }
        // An agent edit absorbed during the write already moved the base forward (it includes this write).
        if (get().revision === revision) set({ revision: next, synced: current });
        set({
          saving: false,
          dirty: get().project !== current,
          lastSavedAt: Date.now(),
          // A write that works again clears an earlier "Could not save".
          status: 'idle',
          error: null,
        });
        return;
      } catch (err: unknown) {
        set({ saving: false });
        if (!isSaveConflict(err) || get().project?.spec.id !== id) {
          set({ status: 'error', error: errorMessage(err) });
          return;
        }
        try {
          const latest = await getVideoSnapshot(id);
          if (get().project?.spec.id !== id) return;
          clearSaveTimer();
          absorb(latest.project, latest.revision);
          clearSaveTimer(); // this loop saves the merge itself
        } catch (reloadErr: unknown) {
          set({ status: 'error', error: errorMessage(reloadErr) });
          return;
        }
      }
    }
    set({
      status: 'error',
      error: 'Could not save: the project kept changing on disk. Try again.',
    });
  };

  /** Saves the copy of a project the studio just closed (no state left to merge into): same revision check,
   * and on a refusal the agent's edit is merged in before trying again. */
  const saveClosed = async (closing: {
    project: VideoProject;
    revision: string;
    synced: VideoProject | null;
  }): Promise<void> => {
    let { project, revision, synced } = closing;
    for (let attempt = 0; attempt < 3; attempt += 1) {
      try {
        await saveVideoIf(project, revision);
        return;
      } catch (err: unknown) {
        if (!isSaveConflict(err)) return;
        const latest = await getVideoSnapshot(project.spec.id);
        const next = reconcile(synced, project, true, latest.project);
        if (!next.dirty) return;
        project = pruneScenes(next.project);
        synced = latest.project;
        revision = latest.revision;
      }
    }
  };

  /** Writes run one after another, so each names the revision the previous one produced. */
  let writing: Promise<void> = Promise.resolve();
  const write = (): Promise<void> => {
    const run = writing.then(writeOnce);
    writing = run.catch(() => undefined);
    return run;
  };
  const writeClosed = (closing: Parameters<typeof saveClosed>[0]): void => {
    writing = writing.then(() => saveClosed(closing)).catch(() => undefined);
  };

  const scheduleSave = () => {
    clearSaveTimer();
    saveTimer = setTimeout(() => {
      saveTimer = null;
      if (!get().project || !get().dirty) return;
      void write();
    }, SAVE_DEBOUNCE_MS);
  };

  /** Writes an edit that is still waiting for the debounce, so switching, closing or Save never drops it. */
  const flushPendingSave = async (): Promise<void> => {
    clearSaveTimer();
    if (!get().project || !get().dirty) return;
    await write();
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
    revision: null,
    synced: null,
    notice: null,

    async openProject(id: string) {
      set({ status: 'loading', error: null });
      try {
        await flushPendingSave();
        const { project, revision } = await getVideoSnapshot(id);
        await setActiveVideo(id);
        set({
          project,
          revision,
          synced: project,
          notice: null,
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

    applyExternal(project: VideoProject, revision: string) {
      absorb(project, revision);
    },

    dismissNotice() {
      set({ notice: null });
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
      clearSaveTimer();
      const { project, dirty, revision, synced } = get();
      if (project && dirty && revision !== null) writeClosed({ project, revision, synced });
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
        revision: null,
        synced: null,
        notice: null,
      });
    },
  };
});
