import type { Clip, VideoProject } from '@archa/bindings';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { readLibraryFile } from '../api/videoApi';
import type {
  LayerSourcesState,
  PreviewImageSource,
  PreviewVideoSource,
} from '../components/viewport/OverlayCanvas';

function isSvgPath(path: string): boolean {
  return path.toLowerCase().endsWith('.svg');
}

function collectClips(project: VideoProject): { images: string[]; videos: Clip[] } {
  const imageSet = new Set<string>();
  const videoMap = new Map<string, Clip>();
  for (const track of project.spec.tracks) {
    if (track.hidden) continue;
    for (const clip of track.clips) {
      if (clip.kind === 'image' && clip.assetPath) {
        imageSet.add(clip.assetPath);
      } else if (clip.kind === 'video' && clip.assetPath) {
        if (!videoMap.has(clip.id)) {
          videoMap.set(clip.id, clip);
        }
      }
    }
  }
  return { images: Array.from(imageSet), videos: Array.from(videoMap.values()) };
}

function mimeForVideo(path: string): string {
  const lower = path.toLowerCase();
  if (lower.endsWith('.webm')) return 'video/webm';
  if (lower.endsWith('.mov')) return 'video/quicktime';
  if (lower.endsWith('.m4v')) return 'video/x-m4v';
  return 'video/mp4';
}

function disposeVideo(vid: PreviewVideoSource): void {
  vid.element.pause();
  vid.element.removeAttribute('src');
  vid.element.load();
  URL.revokeObjectURL(vid.url);
}

async function decodePreviewImage(bytes: ArrayBuffer, path: string): Promise<PreviewImageSource> {
  if (isSvgPath(path)) {
    const url = URL.createObjectURL(new Blob([bytes], { type: 'image/svg+xml' }));
    const img = new Image();
    img.src = url;
    try {
      await img.decode();
    } catch (err) {
      URL.revokeObjectURL(url);
      throw err;
    }
    return {
      source: img,
      natural: { width: img.naturalWidth || 1, height: img.naturalHeight || 1 },
      close: () => URL.revokeObjectURL(url),
    };
  }
  const bitmap = await createImageBitmap(new Blob([bytes]));
  return {
    source: bitmap,
    natural: { width: bitmap.width, height: bitmap.height },
    close: () => bitmap.close(),
  };
}

/**
 * Loads and caches image/SVG and video preview sources for the active project's overlay layers.
 * Note: preview video is limited to 64 MB by `readLibraryFile` and uses the browser's seek;
 * export uses exact FFmpeg-extracted frames instead.
 */
export function useLayerSources(project: VideoProject): LayerSourcesState {
  const imagesRef = useRef(new Map<string, PreviewImageSource>());
  const videosRef = useRef(new Map<string, PreviewVideoSource>());
  /** The file each cached video was read from: clip ids are reused (another project, a deleted clip). */
  const videoPathsRef = useRef(new Map<string, string>());
  const pendingRef = useRef(new Set<string>());
  const errorsRef = useRef(new Map<string, string>());
  const [version, setVersion] = useState(0);
  const mountedRef = useRef(true);

  const bump = useCallback(() => {
    if (mountedRef.current) setVersion((v) => v + 1);
  }, []);

  const needed = useMemo(() => collectClips(project), [project]);
  const imagesKey = needed.images.join('|');
  const videosKey = needed.videos.map((c) => `${c.id}:${c.assetPath ?? ''}`).join('|');

  useEffect(() => {
    for (const path of needed.images) {
      const key = `img:${path}`;
      if (
        imagesRef.current.has(path) ||
        pendingRef.current.has(key) ||
        errorsRef.current.has(key)
      ) {
        continue;
      }
      pendingRef.current.add(key);
      void readLibraryFile(path)
        .then((bytes) => decodePreviewImage(bytes, path))
        .then((decoded) => {
          pendingRef.current.delete(key);
          if (!mountedRef.current) {
            decoded.close();
            return;
          }
          imagesRef.current.set(path, decoded);
          bump();
        })
        .catch((err: unknown) => {
          pendingRef.current.delete(key);
          const message = err instanceof Error ? err.message : String(err);
          errorsRef.current.set(key, `${path}: ${message}`);
          bump();
        });
    }

    // Drop videos whose clip is gone or now shows another file, so a reused clip id never plays the old one.
    const wanted = new Map(needed.videos.map((c) => [c.id, c.assetPath ?? '']));
    for (const [id, vid] of videosRef.current) {
      if (wanted.get(id) === videoPathsRef.current.get(id)) continue;
      disposeVideo(vid);
      videosRef.current.delete(id);
      videoPathsRef.current.delete(id);
      errorsRef.current.delete(`vid:${id}`);
    }

    for (const clip of needed.videos) {
      const path = clip.assetPath;
      if (!path) continue;
      const key = `vid:${clip.id}`;
      if (
        videosRef.current.has(clip.id) ||
        pendingRef.current.has(key) ||
        errorsRef.current.has(key)
      ) {
        continue;
      }
      pendingRef.current.add(key);
      void readLibraryFile(path)
        .then((bytes) => {
          pendingRef.current.delete(key);
          if (!mountedRef.current) return;
          const url = URL.createObjectURL(new Blob([bytes], { type: mimeForVideo(path) }));
          const element = document.createElement('video');
          element.muted = true;
          element.playsInline = true;
          element.preload = 'auto';
          element.src = url;
          const entry: PreviewVideoSource = { element, url, ready: false };
          videosRef.current.set(clip.id, entry);
          videoPathsRef.current.set(clip.id, path);
          const onReady = () => {
            entry.ready = true;
            bump();
          };
          element.addEventListener('loadeddata', onReady, { once: true });
          element.addEventListener('seeked', bump);
          element.addEventListener(
            'error',
            () => {
              errorsRef.current.set(key, `${clip.name || path}: failed to decode video`);
              bump();
            },
            { once: true },
          );
          element.load();
        })
        .catch((err: unknown) => {
          pendingRef.current.delete(key);
          const message = err instanceof Error ? err.message : String(err);
          errorsRef.current.set(key, `${clip.name || path}: ${message}`);
          bump();
        });
    }
  }, [imagesKey, videosKey, needed.images, needed.videos, bump]);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      for (const img of imagesRef.current.values()) {
        img.close();
      }
      imagesRef.current.clear();
      for (const vid of videosRef.current.values()) disposeVideo(vid);
      videosRef.current.clear();
      videoPathsRef.current.clear();
      pendingRef.current.clear();
      errorsRef.current.clear();
    };
  }, []);

  const getImage = useCallback((assetPath: string) => imagesRef.current.get(assetPath) ?? null, []);
  const getVideo = useCallback((clipId: string) => videosRef.current.get(clipId) ?? null, []);
  const errors = useMemo(() => Array.from(errorsRef.current.values()), [version]);

  return { version, errors, getImage, getVideo };
}
