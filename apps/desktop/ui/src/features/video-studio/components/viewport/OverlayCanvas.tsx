import type { VideoProject } from '@archa/bindings';
import { useEffect, useRef } from 'react';
import { overlayLayers } from '../../engine/clips/index';
import type { Size } from '../../engine/compose/index';
import { type DrawItem, drawLayers } from '../../engine/compose/index';

export interface PreviewImageSource {
  source: CanvasImageSource;
  natural: Size;
  close: () => void;
}

export interface PreviewVideoSource {
  element: HTMLVideoElement;
  url: string;
  ready: boolean;
}

export interface LayerSourcesState {
  version: number;
  errors: string[];
  getImage: (assetPath: string) => PreviewImageSource | null;
  getVideo: (clipId: string) => PreviewVideoSource | null;
}

export interface OverlayCanvasProps {
  project: VideoProject;
  playhead: number;
  playing: boolean;
  width: number;
  height: number;
  sources: LayerSourcesState;
}

const VIDEO_DRIFT_SECONDS = 0.15;

/**
 * Transparent 2D canvas stacked above the sandbox iframe. Draws overlay layers
 * using the same `drawLayers` module as export so preview matches export.
 */
export function OverlayCanvas({
  project,
  playhead,
  playing,
  width,
  height,
  sources,
}: OverlayCanvasProps) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const activeVideoIdsRef = useRef(new Set<string>());

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || width <= 0 || height <= 0) return;

    const dpr = window.devicePixelRatio || 1;
    const targetW = Math.max(1, Math.round(width * dpr));
    const targetH = Math.max(1, Math.round(height * dpr));
    if (canvas.width !== targetW || canvas.height !== targetH) {
      canvas.width = targetW;
      canvas.height = targetH;
    }

    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    ctx.clearRect(0, 0, targetW, targetH);

    const layers = overlayLayers(project.spec, playhead);
    const nextActiveVideos = new Set<string>();
    const items: DrawItem[] = [];

    for (const layer of layers) {
      const { clip } = layer;
      if (clip.kind === 'image' && clip.assetPath) {
        const img = sources.getImage(clip.assetPath);
        if (img) {
          items.push({
            kind: 'bitmap',
            source: img.source,
            natural: img.natural,
            layout: clip.layout,
          });
        }
      } else if (clip.kind === 'video' && clip.assetPath) {
        const vid = sources.getVideo(clip.id);
        if (!vid?.ready) continue;
        nextActiveVideos.add(clip.id);
        const el = vid.element;
        const drift = Math.abs(el.currentTime - layer.localT);
        if (playing) {
          if (drift > VIDEO_DRIFT_SECONDS) {
            el.currentTime = layer.localT;
          }
          if (el.paused) {
            void el.play().catch(() => undefined);
          }
        } else {
          if (!el.paused) el.pause();
          if (drift > 0.01 && !el.seeking) {
            el.currentTime = layer.localT;
          }
        }
        items.push({
          kind: 'bitmap',
          source: el,
          natural: { width: el.videoWidth || 1, height: el.videoHeight || 1 },
          layout: clip.layout,
        });
      } else if (clip.kind === 'text' && clip.text) {
        items.push({ kind: 'text', style: clip.text, layout: clip.layout });
      }
    }

    for (const prevId of activeVideoIdsRef.current) {
      if (!nextActiveVideos.has(prevId)) {
        const prev = sources.getVideo(prevId);
        if (prev && !prev.element.paused) prev.element.pause();
      }
    }
    activeVideoIdsRef.current = nextActiveVideos;

    drawLayers(ctx, { width: targetW, height: targetH }, items);
  }, [project, playhead, playing, width, height, sources]);

  useEffect(() => {
    if (playing) return;
    for (const id of activeVideoIdsRef.current) {
      const vid = sources.getVideo(id);
      if (vid && !vid.element.paused) vid.element.pause();
    }
  }, [playing, sources]);

  return <canvas ref={canvasRef} className="pointer-events-none absolute inset-0 h-full w-full" />;
}
