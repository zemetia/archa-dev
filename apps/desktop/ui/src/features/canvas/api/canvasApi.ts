import type { Id } from '@archa/bindings';
import { getPlatform } from '@archa/platform';

export const canvasApi = {
  list: () => getPlatform().documents.list(),
  create: (title: string) => getPlatform().documents.create(title),
  onChanged: (cb: (id: Id) => void) => getPlatform().documents.onChanged(cb),
};
