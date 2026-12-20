import type { ExportFormat, QualityPreset } from '@archa/bindings';
import { Button, Panel, Toast } from '@archa/ui-kit';
import { useExport } from '../hooks/useExport';

const formats: ExportFormat[] = ['pdf', 'svg', 'png'];
const qualities: QualityPreset[] = ['draft', 'standard', 'print'];

export function ExportPanel() {
  const { format, quality, setFormat, setQuality, status, progress, message, canRun, run } =
    useExport();
  return (
    <Panel title="Export">
      <label className="mr-4">
        Format{' '}
        <select value={format} onChange={(e) => setFormat(e.target.value as ExportFormat)}>
          {formats.map((f) => (
            <option key={f}>{f}</option>
          ))}
        </select>
      </label>
      <label className="mr-4">
        Quality{' '}
        <select value={quality} onChange={(e) => setQuality(e.target.value as QualityPreset)}>
          {qualities.map((q) => (
            <option key={q}>{q}</option>
          ))}
        </select>
      </label>
      <Button disabled={!canRun} onClick={() => void run()}>
        Export
      </Button>
      {!canRun && status !== 'running' && (
        <p className="mt-2">Select a document in Canvas first.</p>
      )}
      {status === 'running' && progress && (
        <p className="mt-2">
          {progress.phase} {progress.done}/{progress.total}
        </p>
      )}
      {message && <Toast tone={status === 'error' ? 'error' : 'success'}>{message}</Toast>}
    </Panel>
  );
}
