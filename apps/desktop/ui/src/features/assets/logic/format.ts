import type { AssetKind, Origin as AssetOrigin } from '@archa/bindings';

const KIND_LABELS: Record<AssetKind, string> = {
  image: 'Image',
  svg: 'SVG',
  video: 'Video',
  audio: 'Audio',
  model3d: '3D model',
  texture: 'Texture',
  font: 'Font',
  scene: 'Scene',
  other: 'Other',
};

const ORIGIN_LABELS: Record<AssetOrigin, string> = {
  imported: 'Imported',
  downloaded: 'Downloaded',
  'ai-generated': 'AI generated',
  exported: 'Exported',
};

function formatUnit(value: number, unit: string): string {
  const rounded =
    value >= 100 ? Math.round(value).toString() : value.toFixed(1).replace(/\.0$/, '');
  return `${rounded} ${unit}`;
}

export function formatBytes(n: number): string {
  if (!Number.isFinite(n) || n <= 0) return '0 B';
  if (n < 1024) return `${Math.round(n)} B`;
  const kb = n / 1024;
  if (kb < 1024) return formatUnit(kb, 'KB');
  const mb = kb / 1024;
  if (mb < 1024) return formatUnit(mb, 'MB');
  return formatUnit(mb / 1024, 'GB');
}

export function formatDuration(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds <= 0) return '0:00';
  const total = Math.floor(seconds);
  const hours = Math.floor(total / 3600);
  const mins = Math.floor((total % 3600) / 60);
  const secs = total % 60;
  const secStr = secs.toString().padStart(2, '0');
  if (hours > 0) {
    return `${hours}:${mins.toString().padStart(2, '0')}:${secStr}`;
  }
  return `${mins}:${secStr}`;
}

export function formatDimensions(w?: number | null, h?: number | null): string {
  if (
    w === undefined ||
    w === null ||
    h === undefined ||
    h === null ||
    !Number.isFinite(w) ||
    !Number.isFinite(h) ||
    w <= 0 ||
    h <= 0
  ) {
    return '';
  }
  return `${Math.round(w)} × ${Math.round(h)}`;
}

export function kindLabel(kind: AssetKind): string {
  return KIND_LABELS[kind];
}

export function originLabel(origin: AssetOrigin): string {
  return ORIGIN_LABELS[origin];
}

export function formatDate(unixSeconds: number): string {
  if (!Number.isFinite(unixSeconds)) return '';
  const date = new Date(unixSeconds * 1000);
  const pad = (value: number): string => value.toString().padStart(2, '0');
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} ${pad(
    date.getHours(),
  )}:${pad(date.getMinutes())}`;
}
