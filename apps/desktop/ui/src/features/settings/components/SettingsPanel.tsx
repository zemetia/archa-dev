import { Button, Panel } from '@archa/ui-kit';
import { PluginsSettings } from '../../bg-remove';
import { useSettings } from '../hooks/useSettings';

export function SettingsPanel() {
  const { platform, updateMessage, checkForUpdates } = useSettings();
  return (
    <Panel title="Settings">
      <p className="mb-2">Running on: {platform}</p>
      <Button onClick={() => void checkForUpdates()}>Check for updates</Button>
      {updateMessage && <p className="mt-2">{updateMessage}</p>}
      <PluginsSettings />
    </Panel>
  );
}
