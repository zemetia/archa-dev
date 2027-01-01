import type { VideoSpec } from '@archa/bindings';
import { TriangleAlert } from 'lucide-react';
import { estimateExport, formatBytes, formatSeconds } from '../engine/format';

export interface ExportSummaryProps {
  spec: VideoSpec;
}

function Row({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex justify-between gap-2">
      <span className="text-fg-muted">{label}</span>
      <span className="text-fg">{value}</span>
    </div>
  );
}

export function ExportSummary({ spec }: ExportSummaryProps) {
  const est = estimateExport(spec, 'mp4');
  if (!est) {
    return <div className="text-[11px] text-red-400">This ratio has no valid export size.</div>;
  }
  return (
    <div className="flex flex-col gap-1 rounded-lg bg-panel-2 p-2 text-[11px]">
      <Row label="Output" value={`${est.size.width} × ${est.size.height} px`} />
      <Row label="Frame rate" value={`${est.fps} fps`} />
      <Row
        label={spec.shots.length > 1 ? `Duration (${spec.shots.length} shots)` : 'Duration'}
        value={`${est.durationSeconds.toFixed(1)} s · ${est.frames} frames`}
      />
      <Row label="Export time (estimate)" value={`~${formatSeconds(est.seconds)}`} />
      <Row label="MP4 size (estimate)" value={`~${formatBytes(est.bytes)}`} />
      {est.size.capped && (
        <div className="text-[10px] text-fg-muted">
          Long side limited to 4096 px; the frame was scaled down.
        </div>
      )}
      {est.heavy && (
        <div className="flex items-start gap-1 text-[10px] text-amber-400" role="status">
          <TriangleAlert className="mt-px h-3 w-3 shrink-0" />
          <span>Heavy load: above 1440p export is slow and uses a lot of memory.</span>
        </div>
      )}
    </div>
  );
}
