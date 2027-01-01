import type { VideoSummary } from '@archa/bindings';
import { Check, ChevronDown } from 'lucide-react';
import { type KeyboardEvent, useEffect, useRef, useState } from 'react';
import {
  createVideo,
  duplicateVideo,
  exportVideoBundle,
  importVideoBundle,
  removeVideo,
  renameVideo,
} from '../api/videoApi';
import { useStudioStore } from '../state/studioStore';
import { cn } from './cn';
import { type InlineMode, ProjectMenuActions } from './ProjectMenuActions';

export interface ProjectMenuProps {
  projects: VideoSummary[];
  currentId: string | null;
  currentName: string | null;
  onOpenProject: (id: string) => Promise<void>;
  onCloseProject: () => void;
  onReload: () => Promise<void>;
}

export function ProjectMenu({
  projects,
  currentId,
  currentName,
  onOpenProject,
  onCloseProject,
  onReload,
}: ProjectMenuProps) {
  const [open, setOpen] = useState(false);
  const [mode, setMode] = useState<InlineMode>('none');
  const [draftName, setDraftName] = useState('');
  const [busy, setBusy] = useState(false);
  const [menuError, setMenuError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [activeIndex, setActiveIndex] = useState(0);
  const rootRef = useRef<HTMLDivElement | null>(null);
  const inputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (!open) {
      setMode('none');
      setMenuError(null);
      setNotice(null);
      return;
    }
    const idx = projects.findIndex((p) => p.id === currentId);
    setActiveIndex(Math.max(idx, 0));

    const onMouseDown = (e: MouseEvent) => {
      if (rootRef.current && !rootRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    };
    const onKeyDown = (e: globalThis.KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        if (mode !== 'none') {
          setMode('none');
        } else {
          setOpen(false);
        }
      }
    };
    document.addEventListener('mousedown', onMouseDown);
    window.addEventListener('keydown', onKeyDown);
    return () => {
      document.removeEventListener('mousedown', onMouseDown);
      window.removeEventListener('keydown', onKeyDown);
    };
  }, [currentId, mode, open, projects]);

  useEffect(() => {
    if (mode === 'new' || mode === 'rename') {
      inputRef.current?.focus();
      inputRef.current?.select();
    }
  }, [mode]);

  const handleListKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (mode !== 'none' || projects.length === 0) return;
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      setActiveIndex((i) => (i + 1) % projects.length);
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      setActiveIndex((i) => (i - 1 + projects.length) % projects.length);
    } else if (e.key === 'Enter') {
      const target = projects[activeIndex];
      if (target) {
        e.preventDefault();
        setOpen(false);
        void onOpenProject(target.id);
      }
    }
  };

  const handleCreate = async () => {
    const name = draftName.trim() || 'Untitled video';
    setBusy(true);
    setMenuError(null);
    try {
      const created = await createVideo(name);
      await onReload();
      await onOpenProject(created.spec.id);
      setOpen(false);
    } catch (err: unknown) {
      setMenuError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleRename = async () => {
    if (!currentId) return;
    const name = draftName.trim();
    if (!name) return;
    setBusy(true);
    setMenuError(null);
    try {
      await renameVideo(currentId, name);
      await onReload();
      await onOpenProject(currentId);
      setMode('none');
      setOpen(false);
    } catch (err: unknown) {
      setMenuError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleDuplicate = async () => {
    if (!currentId) return;
    setBusy(true);
    setMenuError(null);
    try {
      const copy = await duplicateVideo(currentId);
      await onReload();
      await onOpenProject(copy.spec.id);
      setOpen(false);
    } catch (err: unknown) {
      setMenuError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleExportBundle = async () => {
    if (!currentId) return;
    setBusy(true);
    setMenuError(null);
    setNotice(null);
    try {
      await useStudioStore.getState().saveNow(); // the bundle holds what is on screen
      const done = await exportVideoBundle(currentId, `${currentName ?? 'video'}.archavideo`);
      if (done) {
        const missing = done.missing.length > 0 ? `, ${done.missing.length} file(s) missing` : '';
        setNotice(`Bundle saved (${done.assets} file(s)${missing}).`);
      }
    } catch (err: unknown) {
      setMenuError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleImportBundle = async () => {
    setBusy(true);
    setMenuError(null);
    setNotice(null);
    try {
      const project = await importVideoBundle();
      if (project) {
        await onReload();
        await onOpenProject(project.spec.id);
        setOpen(false);
      }
    } catch (err: unknown) {
      setMenuError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleDelete = async () => {
    if (!currentId) return;
    setBusy(true);
    setMenuError(null);
    try {
      await removeVideo(currentId);
      onCloseProject();
      await onReload();
      setMode('none');
      setOpen(false);
    } catch (err: unknown) {
      setMenuError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  const label = currentName ?? 'Select project...';

  return (
    <div ref={rootRef} className="relative">
      <button
        type="button"
        aria-haspopup="listbox"
        aria-expanded={open}
        title={label}
        onClick={() => setOpen((prev) => !prev)}
        className="flex h-8 min-w-[140px] max-w-[260px] items-center justify-between gap-2 rounded-lg border border-line bg-panel-2 px-2.5 text-[12px] text-fg transition-colors hover:bg-panel-3 focus-visible:border-accent"
      >
        <span className="truncate">{label}</span>
        <ChevronDown className="h-3.5 w-3.5 shrink-0 text-fg-muted" />
      </button>

      {open && (
        <div
          role="dialog"
          aria-label="Video projects"
          onKeyDown={handleListKeyDown}
          className="absolute left-0 top-9 z-50 w-72 overflow-hidden rounded-xl border border-line bg-panel shadow-xl"
        >
          <ul className="max-h-56 overflow-y-auto p-1">
            {projects.length === 0 ? (
              <li className="px-2.5 py-2 text-[11px] text-fg-muted">No projects yet.</li>
            ) : (
              projects.map((item, idx) => {
                const selected = item.id === currentId;
                return (
                  <li key={item.id}>
                    <button
                      type="button"
                      aria-current={selected ? 'true' : undefined}
                      title={item.name}
                      onMouseEnter={() => setActiveIndex(idx)}
                      onClick={() => {
                        setOpen(false);
                        void onOpenProject(item.id);
                      }}
                      className={cn(
                        'flex w-full items-center gap-2 rounded-lg px-2 py-1.5 text-left transition-colors',
                        idx === activeIndex ? 'bg-panel-3 text-fg' : 'text-fg hover:bg-panel-2',
                      )}
                    >
                      <Check
                        className={cn(
                          'h-3.5 w-3.5 shrink-0 text-accent',
                          selected ? 'opacity-100' : 'opacity-0',
                        )}
                      />
                      <span className="min-w-0 flex-1 truncate text-[12px] font-medium">
                        {item.name}
                      </span>
                      <span className="shrink-0 text-[10px] tabular-nums text-fg-subtle">
                        {item.duration.toFixed(1)}s · {item.aspect.width}:{item.aspect.height}
                      </span>
                    </button>
                  </li>
                );
              })
            )}
          </ul>

          <div className="border-t border-line bg-panel-2/60 p-1.5">
            {menuError && (
              <div
                role="alert"
                className="mb-1.5 rounded bg-danger/15 px-2 py-1 text-[11px] text-danger"
              >
                {menuError}
              </div>
            )}

            {notice && (
              <div
                role="status"
                className="mb-1.5 rounded bg-panel-3 px-2 py-1 text-[11px] text-fg"
              >
                {notice}
              </div>
            )}

            <ProjectMenuActions
              mode={mode}
              busy={busy}
              hasCurrent={currentId !== null}
              currentName={currentName}
              draftName={draftName}
              inputRef={inputRef}
              onDraftChange={setDraftName}
              onSetMode={setMode}
              onStartNew={() => {
                setDraftName('Untitled video');
                setMode('new');
              }}
              onStartRename={() => {
                setDraftName(currentName ?? '');
                setMode('rename');
              }}
              onSubmitName={() => void (mode === 'new' ? handleCreate() : handleRename())}
              onDuplicate={() => void handleDuplicate()}
              onExportBundle={() => void handleExportBundle()}
              onImportBundle={() => void handleImportBundle()}
              onDelete={() => void handleDelete()}
            />
          </div>
        </div>
      )}
    </div>
  );
}
