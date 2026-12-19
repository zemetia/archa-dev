import { useCallback } from 'react';
import { settingsApi } from '../api/settingsApi';
import { useSettingsStore } from '../state/settingsStore';

export function useSettings() {
  const { updateMessage, setUpdateMessage } = useSettingsStore();
  const checkForUpdates = useCallback(async () => {
    try {
      const s = await settingsApi.checkForUpdates();
      setUpdateMessage(
        s.available ? `Update ${s.available} available` : `Up to date (${s.current_version})`,
      );
    } catch (e) {
      setUpdateMessage(e instanceof Error ? e.message : String(e));
    }
  }, [setUpdateMessage]);
  return { platform: settingsApi.platform(), updateMessage, checkForUpdates };
}
