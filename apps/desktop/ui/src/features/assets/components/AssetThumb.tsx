import { useEffect, useRef, useState } from 'react';
import { readAsset, thumbnailOf } from '../api/assetsApi';
import { kindLabel } from '../logic/format';
import type { AssetEntry } from '../types';
import { fileName, kindIcon } from './assetIcons';
import { cn } from './cn';

const MAX_CACHE = 300;
const thumbCache = new Map<string, string>();

function cacheGet(key: string): string | undefined {
  const existing = thumbCache.get(key);
  if (!existing) return undefined;
  thumbCache.delete(key);
  thumbCache.set(key, existing);
  return existing;
}

function cacheSet(key: string, url: string): void {
  if (thumbCache.has(key)) {
    thumbCache.delete(key);
  }
  thumbCache.set(key, url);
  while (thumbCache.size > MAX_CACHE) {
    const oldest = thumbCache.keys().next().value;
    if (oldest === undefined) break;
    const oldUrl = thumbCache.get(oldest);
    thumbCache.delete(oldest);
    if (oldUrl?.startsWith('blob:')) {
      URL.revokeObjectURL(oldUrl);
    }
  }
}

function svgBytesToDataUrl(bytes: ArrayBuffer): string {
  const text = new TextDecoder('utf-8').decode(bytes);
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(text)}`;
}

export interface AssetThumbProps {
  entry: AssetEntry;
  size: number;
  className?: string;
}

export function AssetThumb({ entry, size, className }: AssetThumbProps) {
  // Rust makes a JPEG for pictures, and the first frame (FFmpeg) for videos and GIFs.
  const isThumbImage = entry.kind === 'image' || entry.kind === 'video';
  const isSvg = entry.kind === 'svg';
  const loadable = isThumbImage || isSvg;

  const containerRef = useRef<HTMLDivElement | null>(null);
  const [visible, setVisible] = useState(false);
  const [src, setSrc] = useState<string | null>(() =>
    loadable ? (cacheGet(entry.sha256) ?? null) : null,
  );
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    setFailed(false);
    if (!loadable) {
      setSrc(null);
      return;
    }
    const cached = cacheGet(entry.sha256);
    if (cached) {
      setSrc(cached);
    } else {
      setSrc(null);
    }
  }, [entry.sha256, loadable]);

  useEffect(() => {
    if (!loadable || visible) return;
    const el = containerRef.current;
    if (!el || typeof IntersectionObserver === 'undefined') {
      setVisible(true);
      return;
    }
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((item) => item.isIntersecting)) {
          setVisible(true);
          observer.disconnect();
        }
      },
      { rootMargin: '80px' },
    );
    observer.observe(el);
    return () => observer.disconnect();
  }, [loadable, visible]);

  useEffect(() => {
    if (!loadable || !visible || src || failed) return;
    let active = true;
    const cached = cacheGet(entry.sha256);
    if (cached) {
      setSrc(cached);
      return;
    }
    const load = isSvg
      ? readAsset(entry.path).then((buf) => svgBytesToDataUrl(buf))
      : thumbnailOf(entry.path).then((buf) =>
          URL.createObjectURL(new Blob([buf], { type: 'image/png' })),
        );

    load
      .then((url) => {
        if (!active) {
          if (url.startsWith('blob:') && !thumbCache.has(entry.sha256)) {
            URL.revokeObjectURL(url);
          }
          return;
        }
        cacheSet(entry.sha256, url);
        setSrc(url);
      })
      .catch(() => {
        if (active) setFailed(true);
      });

    return () => {
      active = false;
    };
  }, [entry.path, entry.sha256, failed, isSvg, loadable, src, visible]);

  const Icon = kindIcon(entry.kind);

  return (
    <div
      ref={containerRef}
      style={{ width: size, height: size }}
      className={cn(
        'flex shrink-0 flex-col items-center justify-center overflow-hidden rounded-lg bg-panel-2 text-fg-muted',
        className,
      )}
    >
      {src && !failed ? (
        <img
          src={src}
          alt={fileName(entry.path)}
          draggable={false}
          onError={() => setFailed(true)}
          className="h-full w-full object-contain"
        />
      ) : (
        <div className="flex flex-col items-center justify-center gap-1 p-1">
          <Icon className="h-5 w-5" aria-hidden="true" />
          <span className="text-[9px] uppercase tracking-wide">{kindLabel(entry.kind)}</span>
        </div>
      )}
    </div>
  );
}
