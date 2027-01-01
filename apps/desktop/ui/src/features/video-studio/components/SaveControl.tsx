import { Check, Loader2, Save, TriangleAlert } from 'lucide-react';
import { saveStatus } from '../state/saveStatus';

export interface SaveControlProps {
  disabled: boolean;
  dirty: boolean;
  saving: boolean;
  failed: boolean;
  lastSavedAt: number | null;
  onSave: () => void;
}

/** "Saved / Unsaved changes / Saving / Could not save" and a Save button (Ctrl+S). */
export function SaveControl({
  disabled,
  dirty,
  saving,
  failed,
  lastSavedAt,
  onSave,
}: SaveControlProps) {
  const state = saveStatus({ dirty, saving, failed });
  const Icon =
    state.kind === 'saving'
      ? Loader2
      : state.kind === 'failed'
        ? TriangleAlert
        : state.kind === 'unsaved'
          ? Save
          : Check;
  return (
    <div className="flex items-center gap-2">
      <span
        role="status"
        aria-live="polite"
        data-save-state={state.kind}
        className="flex items-center gap-1 text-[11px] text-fg-muted"
        title={lastSavedAt ? `Last saved ${new Date(lastSavedAt).toLocaleTimeString()}` : undefined}
      >
        <Icon className={state.kind === 'saving' ? 'h-3 w-3 animate-spin' : 'h-3 w-3'} />
        {state.label}
      </span>
      <button
        type="button"
        disabled={disabled || saving}
        onClick={onSave}
        title="Save the project (Ctrl+S)"
        aria-label="Save project"
        className="flex h-8 items-center gap-1.5 rounded-lg border border-line bg-panel-2 px-2.5 text-[12px] text-fg transition-colors hover:bg-panel-3 disabled:pointer-events-none disabled:opacity-40"
      >
        <Save className="h-3.5 w-3.5" />
        <span>Save</span>
      </button>
    </div>
  );
}
