import { getPlatform } from '@archa/platform';

export const browserApi = {
  state: () => getPlatform().browser.getState(),
  setBounds: (rect: { x: number; y: number; width: number; height: number } | null) =>
    getPlatform().browser.setBounds(rect),
  navigate: (url: string) => getPlatform().browser.navigate(url),
  snapshot: () => getPlatform().browser.snapshot(),
};
