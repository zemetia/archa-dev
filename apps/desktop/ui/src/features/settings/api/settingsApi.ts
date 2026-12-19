import { getPlatform } from '@archa/platform';

export const settingsApi = {
  platform: () => getPlatform().kind,
  checkForUpdates: () => getPlatform().updater.check(),
};
