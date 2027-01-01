import type { ClipKind, EffectKind } from '@archa/bindings';
import { Plus } from 'lucide-react';
import { effectsForClipKind } from '../engineBridge';

export interface EffectPresetsProps {
  clipKind: ClipKind;
  onAdd: (kind: EffectKind) => void;
}

const SHORT_LABELS: Record<EffectKind, string> = {
  fadeIn: 'Fade in',
  fadeOut: 'Fade out',
  kenBurns: 'Ken Burns',
  blur: 'Blur',
  colorGrade: 'Color grade',
  textIn: 'Text in',
  textOut: 'Text out',
};

export function EffectPresets({ clipKind, onAdd }: EffectPresetsProps) {
  const options = effectsForClipKind(clipKind);
  if (options.length === 0) return null;

  return (
    <div className="flex flex-wrap gap-1.5">
      {options.map((info) => (
        <button
          key={info.kind}
          type="button"
          onClick={() => onAdd(info.kind)}
          className="flex h-6 items-center gap-1 rounded-md border border-line bg-panel-2 px-2 text-[10px] font-medium text-fg-muted transition-colors hover:border-accent/50 hover:bg-panel-3 hover:text-fg"
        >
          <Plus className="h-2.5 w-2.5" />
          <span>{SHORT_LABELS[info.kind] ?? info.label}</span>
        </button>
      ))}
    </div>
  );
}
