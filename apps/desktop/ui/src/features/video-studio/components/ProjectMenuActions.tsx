import { Copy, FileDown, FileUp, Pencil, Plus, Trash2 } from 'lucide-react';
import type { RefObject } from 'react';

export type InlineMode = 'none' | 'new' | 'rename' | 'delete';

export interface ProjectMenuActionsProps {
  mode: InlineMode;
  busy: boolean;
  hasCurrent: boolean;
  currentName: string | null;
  draftName: string;
  inputRef: RefObject<HTMLInputElement | null>;
  onDraftChange: (name: string) => void;
  onSetMode: (mode: InlineMode) => void;
  onStartNew: () => void;
  onStartRename: () => void;
  onSubmitName: () => void;
  onDuplicate: () => void;
  onExportBundle: () => void;
  onImportBundle: () => void;
  onDelete: () => void;
}

/** The footer of the project menu: the name form, the delete confirmation or the action list. */
export function ProjectMenuActions({
  mode,
  busy,
  hasCurrent,
  currentName,
  draftName,
  inputRef,
  onDraftChange,
  onSetMode,
  onStartNew,
  onStartRename,
  onSubmitName,
  onDuplicate,
  onExportBundle,
  onImportBundle,
  onDelete,
}: ProjectMenuActionsProps) {
  return (
    <>
      {mode === 'new' || mode === 'rename' ? (
        <form
          onSubmit={(e) => {
            e.preventDefault();
            onSubmitName();
          }}
          className="flex flex-col gap-1.5 p-1"
        >
          <input
            ref={inputRef}
            type="text"
            value={draftName}
            placeholder="Project name"
            disabled={busy}
            aria-label={mode === 'new' ? 'New project name' : 'Rename project'}
            onChange={(e) => onDraftChange(e.target.value)}
            className="h-7 rounded-lg border border-line bg-panel px-2 text-[11px] text-fg outline-none focus:border-accent"
          />
          <div className="flex justify-end gap-1">
            <button
              type="button"
              disabled={busy}
              onClick={() => onSetMode('none')}
              className="h-6 rounded px-2 text-[11px] text-fg-muted hover:bg-panel-3 hover:text-fg"
            >
              Cancel
            </button>
            <button
              type="submit"
              disabled={busy}
              className="h-6 rounded bg-accent px-2 text-[11px] font-medium text-white hover:opacity-90 disabled:opacity-50"
            >
              {mode === 'new' ? 'Create' : 'Save'}
            </button>
          </div>
        </form>
      ) : mode === 'delete' ? (
        <div className="flex flex-col gap-1.5 p-1">
          <div className="text-[11px] text-fg">
            Delete <span className="font-semibold">{currentName}</span>?
          </div>
          <div className="flex justify-end gap-1">
            <button
              type="button"
              disabled={busy}
              onClick={() => onSetMode('none')}
              className="h-6 rounded px-2 text-[11px] text-fg-muted hover:bg-panel-3 hover:text-fg"
            >
              Cancel
            </button>
            <button
              type="button"
              disabled={busy}
              onClick={onDelete}
              className="h-6 rounded bg-danger px-2 text-[11px] font-medium text-white hover:opacity-90 disabled:opacity-50"
            >
              Delete
            </button>
          </div>
        </div>
      ) : (
        <div className="flex flex-col gap-0.5">
          <button
            type="button"
            disabled={busy}
            onClick={onStartNew}
            className="flex items-center gap-2 rounded-lg px-2 py-1.5 text-[11px] text-fg hover:bg-panel-3"
          >
            <Plus className="h-3.5 w-3.5 text-fg-muted" />
            <span>New project</span>
          </button>
          <button
            type="button"
            disabled={busy}
            onClick={onImportBundle}
            className="flex items-center gap-2 rounded-lg px-2 py-1.5 text-[11px] text-fg hover:bg-panel-3"
          >
            <FileUp className="h-3.5 w-3.5 text-fg-muted" />
            <span>Import bundle (.archavideo)…</span>
          </button>
          {hasCurrent && (
            <>
              <button
                type="button"
                disabled={busy}
                onClick={onExportBundle}
                className="flex items-center gap-2 rounded-lg px-2 py-1.5 text-[11px] text-fg hover:bg-panel-3"
              >
                <FileDown className="h-3.5 w-3.5 text-fg-muted" />
                <span>Export bundle (.archavideo)…</span>
              </button>
              <button
                type="button"
                disabled={busy}
                onClick={onStartRename}
                className="flex items-center gap-2 rounded-lg px-2 py-1.5 text-[11px] text-fg hover:bg-panel-3"
              >
                <Pencil className="h-3.5 w-3.5 text-fg-muted" />
                <span>Rename</span>
              </button>
              <button
                type="button"
                disabled={busy}
                onClick={onDuplicate}
                className="flex items-center gap-2 rounded-lg px-2 py-1.5 text-[11px] text-fg hover:bg-panel-3"
              >
                <Copy className="h-3.5 w-3.5 text-fg-muted" />
                <span>Duplicate</span>
              </button>
              <button
                type="button"
                disabled={busy}
                onClick={() => onSetMode('delete')}
                className="flex items-center gap-2 rounded-lg px-2 py-1.5 text-[11px] text-danger hover:bg-danger/15"
              >
                <Trash2 className="h-3.5 w-3.5" />
                <span>Delete</span>
              </button>
            </>
          )}
        </div>
      )}
    </>
  );
}
