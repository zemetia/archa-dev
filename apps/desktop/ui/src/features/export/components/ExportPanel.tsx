import type { ExportFormat, QualityPreset } from '@archa/bindings';
import { Panel } from '@archa/ui-kit';
import { useExport } from '../hooks/useExport';

const formats: ExportFormat[] = ['pdf', 'svg', 'png'];
const qualities: QualityPreset[] = ['draft', 'standard', 'print'];

export function ExportPanel() {
  const { format, quality, setFormat, setQuality } = useExport();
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
      <label>
        Quality{' '}
        <select value={quality} onChange={(e) => setQuality(e.target.value as QualityPreset)}>
          {qualities.map((q) => (
            <option key={q}>{q}</option>
          ))}
        </select>
      </label>
    </Panel>
  );
}
