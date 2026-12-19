import { getPlatform } from '@archa/platform';

export const browserApi = {
  state: () => getPlatform().browser.getState(),
};
