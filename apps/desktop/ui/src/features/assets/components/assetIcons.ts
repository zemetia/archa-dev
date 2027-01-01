import {
  Box,
  File,
  FileCode,
  FileJson,
  Film,
  Image,
  Layers,
  type LucideIcon,
  Music,
  Type,
} from 'lucide-react';
import type { AssetKind } from '../types';

export const ASSET_DRAG_TYPE = 'application/x-archa-assets';

const KIND_ICONS: Record<AssetKind, LucideIcon> = {
  image: Image,
  svg: FileCode,
  video: Film,
  audio: Music,
  model3d: Box,
  texture: Layers,
  font: Type,
  scene: FileJson,
  other: File,
};

export function kindIcon(kind: AssetKind): LucideIcon {
  return KIND_ICONS[kind] ?? File;
}

export function fileName(path: string): string {
  const idx = path.lastIndexOf('/');
  return idx >= 0 ? path.slice(idx + 1) : path;
}

export function fileExt(path: string): string {
  const name = fileName(path);
  const idx = name.lastIndexOf('.');
  return idx >= 0 ? name.slice(idx + 1).toLowerCase() : '';
}

export function isGifPath(path: string): boolean {
  return fileExt(path) === 'gif';
}

export function isGltfPath(path: string): boolean {
  const ext = fileExt(path);
  return ext === 'glb' || ext === 'gltf';
}

export function mimeForKind(path: string, kind: AssetKind): string {
  if (kind === 'svg') return 'image/svg+xml';
  const ext = fileExt(path);
  if (kind === 'image') {
    if (ext === 'jpg' || ext === 'jpeg') return 'image/jpeg';
    if (ext === 'webp') return 'image/webp';
    if (ext === 'gif') return 'image/gif';
    if (ext === 'avif') return 'image/avif';
    return 'image/png';
  }
  if (kind === 'video') {
    if (ext === 'webm') return 'video/webm';
    if (ext === 'mov') return 'video/quicktime';
    return 'video/mp4';
  }
  if (kind === 'audio') {
    if (ext === 'wav') return 'audio/wav';
    if (ext === 'ogg') return 'audio/ogg';
    if (ext === 'm4a') return 'audio/mp4';
    if (ext === 'flac') return 'audio/flac';
    return 'audio/mpeg';
  }
  return 'application/octet-stream';
}

export function readDraggedPaths(dataTransfer: DataTransfer): string[] {
  const raw = dataTransfer.getData(ASSET_DRAG_TYPE);
  if (!raw) return [];
  try {
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed.filter((item): item is string => typeof item === 'string');
  } catch {
    return [];
  }
}
