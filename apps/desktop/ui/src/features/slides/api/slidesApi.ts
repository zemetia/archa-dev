import type { Id } from '@archa/bindings';
import { getPlatform } from '@archa/platform';

export const slidesApi = {
  /** Pages of one document: `documents.get` (platform -> `get_document` -> `archa-api`), keeping only the pages. */
  load: async (id: Id) => (await getPlatform().documents.get(id)).pages,
  onDocumentsChanged: (cb: () => void) => getPlatform().documents.onChanged(() => cb()),
};
