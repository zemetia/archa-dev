import type { Id } from '@archa/bindings';
import { getPlatform } from '@archa/platform';

export const slidesApi = {
  /** Loads the full document (`documents.get` -> `archa-api`). */
  loadDocument: (id: Id) => getPlatform().documents.get(id),
  /** Applies document ops directly to Rust (`archa-api` + undo history + `document:changed`). */
  applyOps: (id: Id, ops: unknown[]) => getPlatform().documents.applyOps(id, ops),
  undo: (id: Id) => getPlatform().documents.undo(id),
  redo: (id: Id) => getPlatform().documents.redo(id),
  onDocumentsChanged: (cb: (id: Id) => void) => getPlatform().documents.onChanged(cb),
};
