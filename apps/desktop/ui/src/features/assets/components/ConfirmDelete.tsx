import type { AssetUse } from '@archa/bindings';
import { useEffect } from 'react';

export interface ConfirmDeleteProps {
  paths: string[];
  usage: AssetUse[];
  onConfirm: () => void;
  onCancel: () => void;
}

export function ConfirmDelete({ paths, usage, onConfirm, onCancel }: ConfirmDeleteProps) {
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        event.stopPropagation();
        onCancel();
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [onCancel]);

  const count = paths.length;
  const itemLabel = count === 1 ? '1 asset' : `${count} assets`;
  const names = usage.map((u) => u.videoName).join(', ');

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4"
      role="presentation"
    >
      <dialog
        open
        aria-label="Confirm delete"
        className="static m-0 w-full max-w-sm rounded-xl border border-line bg-panel p-4 text-fg shadow-xl"
      >
        <div className="flex flex-col gap-3">
          <h2 className="text-[12px] font-semibold text-fg">Delete {itemLabel}?</h2>
          <p className="text-[11px] text-fg-muted">
            This will remove {itemLabel} from your asset library.
          </p>
          {usage.length > 0 && (
            <p
              role="alert"
              className="rounded-lg border border-red-500/40 bg-red-500/10 p-2 text-[11px] text-red-300"
            >
              Used by {usage.length} video project(s): {names}. Deleting breaks their pictures.
            </p>
          )}
          <div className="flex items-center justify-end gap-2">
            <button
              type="button"
              onClick={onCancel}
              className="h-7 rounded-lg border border-line bg-panel-2 px-3 text-[11px] text-fg-muted transition-colors hover:bg-panel-3 hover:text-fg"
            >
              Cancel
            </button>
            <button
              type="button"
              onClick={onConfirm}
              className="h-7 rounded-lg bg-red-600 px-3 text-[11px] font-medium text-white transition-opacity hover:opacity-90"
            >
              Delete
            </button>
          </div>
        </div>
      </dialog>
    </div>
  );
}
