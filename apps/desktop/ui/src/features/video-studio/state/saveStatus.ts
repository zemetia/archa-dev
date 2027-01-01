export type SaveStatusKind = 'saved' | 'unsaved' | 'saving' | 'failed';

export interface SaveStatus {
  readonly kind: SaveStatusKind;
  readonly label: string;
}

/** What the save indicator says, from the store flags. A failed write wins over everything; a write in flight over "unsaved". */
export function saveStatus(flags: {
  dirty: boolean;
  saving: boolean;
  failed: boolean;
}): SaveStatus {
  if (flags.failed) return { kind: 'failed', label: 'Could not save' };
  if (flags.saving) return { kind: 'saving', label: 'Saving…' };
  if (flags.dirty) return { kind: 'unsaved', label: 'Unsaved changes' };
  return { kind: 'saved', label: 'Saved' };
}
