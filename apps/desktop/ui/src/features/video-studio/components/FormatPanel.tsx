import type { VideoSpec } from '@archa/bindings';
import { FPS_OPTIONS } from '../engine/format';
import { setFormat, setFps, setResolution } from '../engine/specEdit';
import { cn } from './cn';
import { CustomSize } from './CustomSize';
import { ExportSummary } from './ExportSummary';
import { RatioGrid } from './RatioGrid';
import { ResolutionPicker } from './ResolutionPicker';

export interface FormatPanelProps {
  spec: VideoSpec;
  onUpdateSpec: (fn: (spec: VideoSpec) => VideoSpec) => void;
}

function Group({
  title,
  hint,
  children,
}: {
  title: string;
  hint?: string;
  children: React.ReactNode;
}) {
  return (
    <div className="flex flex-col gap-1.5">
      <div className="flex items-baseline justify-between">
        <span className="text-[11px] font-medium text-fg-muted">{title}</span>
        {hint && <span className="text-[10px] text-fg-muted opacity-70">{hint}</span>}
      </div>
      {children}
    </div>
  );
}

/** One place for ratio, resolution, frame rate and the export summary; stored in the spec. */
export function FormatPanel({ spec, onUpdateSpec }: FormatPanelProps) {
  return (
    <section
      aria-label="Format"
      className="flex flex-col gap-3 rounded-xl border border-line bg-panel p-3"
    >
      <div className="text-[11px] font-semibold text-fg">Format</div>
      <Group title="Ratio">
        <RatioGrid
          value={spec.aspect}
          onChange={(aspect) => onUpdateSpec((s) => setFormat(s, aspect, s.resolution))}
        />
      </Group>
      <Group title="Size" hint="pixels">
        <CustomSize
          value={{ aspect: spec.aspect, resolution: spec.resolution }}
          onChange={(next) => onUpdateSpec((s) => setFormat(s, next.aspect, next.resolution))}
        />
      </Group>
      <Group title="Resolution" hint="short side">
        <ResolutionPicker
          value={spec.resolution}
          onChange={(resolution) => onUpdateSpec((s) => setResolution(s, resolution))}
        />
      </Group>
      <Group title="Frame rate">
        <fieldset
          className="m-0 grid min-w-0 grid-cols-3 gap-0.5 rounded-lg border-0 bg-panel-2 p-0.5"
          aria-label="Frame rate"
        >
          {FPS_OPTIONS.map((fps) => (
            <button
              key={fps}
              type="button"
              aria-pressed={spec.fps === fps}
              onClick={() => onUpdateSpec((s) => setFps(s, fps))}
              className={cn(
                'rounded-md py-1 text-[11px] font-medium transition-colors',
                spec.fps === fps
                  ? 'bg-accent text-white'
                  : 'text-fg-muted hover:bg-panel-3 hover:text-fg',
              )}
            >
              {fps} fps
            </button>
          ))}
        </fieldset>
      </Group>
      <ExportSummary spec={spec} />
    </section>
  );
}
