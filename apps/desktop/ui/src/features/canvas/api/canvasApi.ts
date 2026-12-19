import { getPlatform } from '@archa/platform';

export const canvasApi = {
  list: () => getPlatform().documents.list(),
  create: (title: string) => getPlatform().documents.create(title),
};
