import { Panel } from '@archa/ui-kit';
import { useBrowser } from '../hooks/useBrowser';

export function BrowserPanel() {
  const { status } = useBrowser();
  return (
    <Panel title="Browser">
      <pre className="text-xs">{JSON.stringify(status, null, 2)}</pre>
    </Panel>
  );
}
