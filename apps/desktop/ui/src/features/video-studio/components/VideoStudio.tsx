import { ArrowLeft, ImagePlus, X } from 'lucide-react';
import { type ReactNode, useMemo, useState } from 'react';
import { type AssetEntry, AssetsPanel } from '../../assets';
import { findClip } from '../engine/clips';
import { addShotAsset } from '../engine/specEdit';
import { useAudioPreview } from '../hooks/useAudioPreview';
import { useSpaceToggle } from '../hooks/useSpaceToggle';
import { useTimelineKeys } from '../hooks/useTimelineKeys';
import { useVideoProjects } from '../hooks/useVideoProjects';
import { useVideoSync } from '../hooks/useVideoSync';
import { useStudioStore } from '../state/studioStore';
import { ClipProperties } from './ClipProperties';
import { cn } from './cn';
import { EmptyState } from './EmptyState';
import { ExportMenu, type ExportOptions } from './ExportMenu';
import { ProjectMenu } from './ProjectMenu';
import { Properties } from './Properties';
import { SaveControl } from './SaveControl';
import { Storyboard } from './Storyboard';
import { Timeline } from './Timeline';
import { Viewport } from './Viewport';

export interface VideoStudioProps {
  leftSlot: ReactNode;
  onExport: (options: ExportOptions) => void;
  onPlaceOnCanvas: () => void;
  onClose: () => void;
}

type RightTab = 'properties' | 'storyboard' | 'assets';

export function VideoStudio({ leftSlot, onExport, onPlaceOnCanvas, onClose }: VideoStudioProps) {
  const project = useStudioStore((s) => s.project);
  const playhead = useStudioStore((s) => s.playhead);
  const playing = useStudioStore((s) => s.playing);
  const selectedShotId = useStudioStore((s) => s.selectedShotId);
  const selectedClipId = useStudioStore((s) => s.selectedClipId);
  const canUndo = useStudioStore((s) => s.canUndo);
  const canRedo = useStudioStore((s) => s.canRedo);
  const status = useStudioStore((s) => s.status);
  const dirty = useStudioStore((s) => s.dirty);
  const saving = useStudioStore((s) => s.saving);
  const lastSavedAt = useStudioStore((s) => s.lastSavedAt);
  const saveNow = useStudioStore((s) => s.saveNow);
  const error = useStudioStore((s) => s.error);
  const notice = useStudioStore((s) => s.notice);
  const dismissNotice = useStudioStore((s) => s.dismissNotice);
  const openProject = useStudioStore((s) => s.openProject);
  const closeProject = useStudioStore((s) => s.closeProject);
  const updateSpec = useStudioStore((s) => s.updateSpec);
  const undo = useStudioStore((s) => s.undo);
  const redo = useStudioStore((s) => s.redo);
  const togglePlay = useStudioStore((s) => s.togglePlay);
  const seek = useStudioStore((s) => s.seek);
  const selectClip = useStudioStore((s) => s.selectClip);

  const [rightTab, setRightTab] = useState<RightTab>('properties');
  const { projects, loading: listLoading, error: listError, reload } = useVideoProjects();

  useVideoSync(() => {
    void reload();
  });
  useAudioPreview(project?.spec ?? null, playhead, playing);
  useSpaceToggle(Boolean(project));
  useTimelineKeys(Boolean(project));

  const useInScene = (entry: AssetEntry) => {
    const shotId = selectedShotId ?? project?.spec.shots[0]?.id;
    if (shotId) updateSpec((spec) => addShotAsset(spec, shotId, entry.path));
  };

  const selectedShot = useMemo(() => {
    if (!project) return null;
    return (
      project.spec.shots.find((shot) => shot.id === selectedShotId) ?? project.spec.shots[0] ?? null
    );
  }, [project, selectedShotId]);

  const selectedClip = useMemo(() => {
    if (!project || !selectedClipId) return null;
    return findClip(project.spec, selectedClipId)?.clip ?? null;
  }, [project, selectedClipId]);

  return (
    <div className="flex h-full w-full flex-col bg-bg text-[12px] text-fg">
      <header className="flex h-12 shrink-0 items-center gap-3 border-b border-line bg-panel px-3">
        <button
          type="button"
          onClick={onClose}
          title="Back to canvas"
          aria-label="Back to canvas"
          className="flex h-8 items-center gap-1.5 rounded-lg border border-line bg-panel-2 px-2.5 text-[12px] text-fg-muted transition-colors hover:bg-panel-3 hover:text-fg"
        >
          <ArrowLeft className="h-3.5 w-3.5" />
          <span>Back</span>
        </button>

        <ProjectMenu
          projects={projects}
          currentId={project?.spec.id ?? null}
          currentName={project?.spec.name ?? null}
          onOpenProject={openProject}
          onCloseProject={closeProject}
          onReload={reload}
        />

        <div className="ml-auto flex items-center gap-2">
          <SaveControl
            disabled={!project}
            dirty={dirty}
            saving={saving}
            failed={status === 'error'}
            lastSavedAt={lastSavedAt}
            onSave={() => void saveNow()}
          />
          <button
            type="button"
            disabled={!project}
            onClick={onPlaceOnCanvas}
            title="Place poster frame on canvas"
            aria-label="Place on canvas"
            className="flex h-8 items-center gap-1.5 rounded-lg border border-line bg-panel-2 px-2.5 text-[12px] text-fg transition-colors hover:bg-panel-3 disabled:pointer-events-none disabled:opacity-40"
          >
            <ImagePlus className="h-3.5 w-3.5" />
            <span>Place on canvas</span>
          </button>
          <ExportMenu disabled={!project} onExport={onExport} />
        </div>
      </header>

      <div className="flex min-h-0 flex-1">
        <aside className="flex w-80 shrink-0 flex-col border-r border-line bg-panel">
          {leftSlot}
        </aside>

        <main className="flex min-w-0 flex-1 flex-col gap-3 p-3">
          {status === 'error' && error && (
            <div
              role="alert"
              className="rounded-xl border border-red-500/40 bg-red-500/10 px-3 py-2 text-[12px] text-red-300"
            >
              {error}
            </div>
          )}
          {notice && (
            <div
              role="status"
              className="flex items-start gap-2 rounded-xl border border-line bg-panel-2 px-3 py-2 text-[12px] text-fg"
            >
              <span className="flex-1">{notice}</span>
              <button
                type="button"
                onClick={dismissNotice}
                aria-label="Dismiss"
                className="text-fg-muted transition-colors hover:text-fg"
              >
                <X className="h-3.5 w-3.5" />
              </button>
            </div>
          )}
          {project ? (
            <>
              <Viewport project={project} playhead={playhead} playing={playing} />
              <Timeline
                spec={project.spec}
                playhead={playhead}
                playing={playing}
                selectedClipId={selectedClipId}
                canUndo={canUndo}
                canRedo={canRedo}
                onTogglePlay={togglePlay}
                onSeek={seek}
                onSelectClip={selectClip}
                onUpdateSpec={updateSpec}
                onUndo={undo}
                onRedo={redo}
              />
            </>
          ) : (
            <EmptyState
              projects={projects}
              loading={listLoading || status === 'loading'}
              error={listError}
              onOpenProject={(id) => void openProject(id)}
            />
          )}
        </main>

        <aside
          className={cn(
            'flex shrink-0 flex-col border-l border-line bg-panel-2',
            rightTab === 'assets' ? 'w-[460px]' : 'w-72',
          )}
        >
          <div className="grid shrink-0 grid-cols-3 border-b border-line bg-panel p-1">
            {(['properties', 'storyboard', 'assets'] as const).map((tab) => (
              <button
                key={tab}
                type="button"
                aria-pressed={rightTab === tab}
                onClick={() => setRightTab(tab)}
                className={cn(
                  'rounded-lg py-1.5 text-[11px] font-medium capitalize transition-colors',
                  rightTab === tab ? 'bg-panel-3 text-fg' : 'text-fg-muted hover:text-fg',
                )}
              >
                {tab}
              </button>
            ))}
          </div>
          <div className="min-h-0 flex-1 overflow-y-auto">
            {rightTab === 'assets' ? (
              <AssetsPanel onUse={project ? useInScene : undefined} />
            ) : !project ? (
              <div className="p-4 text-[11px] text-fg-muted">Open or create a video project.</div>
            ) : rightTab === 'properties' ? (
              <>
                {selectedClip && (
                  <ClipProperties
                    spec={project.spec}
                    clip={selectedClip}
                    shot={
                      selectedClip.kind === 'scene' && selectedClip.shotId
                        ? (project.spec.shots.find((s) => s.id === selectedClip.shotId) ?? null)
                        : null
                    }
                    playhead={playhead}
                    onSeek={seek}
                    onUpdateSpec={updateSpec}
                  />
                )}
                <Properties spec={project.spec} shot={selectedShot} onUpdateSpec={updateSpec} />
              </>
            ) : (
              <Storyboard
                spec={project.spec}
                selectedClipId={selectedClipId}
                onSelectClip={(id, start) => {
                  selectClip(id);
                  seek(start);
                }}
              />
            )}
          </div>
        </aside>
      </div>
    </div>
  );
}
