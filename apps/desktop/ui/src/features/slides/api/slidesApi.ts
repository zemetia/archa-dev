import type { Id } from '@archa/bindings';
import { getPlatform } from '@archa/platform';

export const slidesApi = {
  /** Slides of one document: `documents.get` (platform -> `get_document` -> `archa-api`), keeping only the slides. */
  load: async (id: Id) => (await getPlatform().documents.get(id)).slides,
  onDocumentsChanged: (cb: () => void) => getPlatform().documents.onChanged(() => cb()),
};
