import type { VideoProject } from '@archa/bindings';
import { useEffect, useRef } from 'react';
import {
  type DrawItem,
  drawLayers,
  type PlannedLayer,
  planFrame,
  type Size,
} from '../../engine/compose/index';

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

/** A scene picture rendered by the sandbox for a planned scene layer (snapshot path). */
export interface SceneFrame {
  layer: PlannedLayer;
  bitmap: ImageBitmap;
}

export interface OverlayCanvasProps {
  project: VideoProject;
  playhead: number;
  playing: boolean;
  width: number;
  height: number;
  sources: LayerSourcesState;
  sceneFrames: readonly SceneFrame[];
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
  sceneFrames,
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

    const layers = planFrame(project.spec, playhead).overlays;
    const nextActiveVideos = new Set<string>();
    const sceneItems: DrawItem[] = sceneFrames.map(({ layer, bitmap }) => ({
      kind: 'bitmap',
      source: bitmap,
      natural: { width: bitmap.width, height: bitmap.height },
      layout: layer.layout,
      style: layer.style,
    }));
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
            layout: layer.layout,
            style: layer.style,
          });
        }
      } else if (clip.kind === 'video' && clip.assetPath) {
        const vid = sources.getVideo(clip.id);
        if (!vid?.ready) continue;
        nextActiveVideos.add(clip.id);
        const el = vid.element;
        const drift = Math.abs(el.currentTime - layer.sourceT);
        if (playing) {
          if (drift > VIDEO_DRIFT_SECONDS) {
            el.currentTime = layer.sourceT;
          }
          if (el.paused) {
            void el.play().catch(() => undefined);
          }
        } else {
          if (!el.paused) el.pause();
          if (drift > 0.01 && !el.seeking) {
            el.currentTime = layer.sourceT;
          }
        }
        items.push({
          kind: 'bitmap',
          source: el,
          natural: { width: el.videoWidth || 1, height: el.videoHeight || 1 },
          layout: layer.layout,
          style: layer.style,
        });
      } else if (clip.kind === 'text' && clip.text) {
        items.push({
          kind: 'text',
          style: clip.text,
          layout: layer.layout,
          layerStyle: layer.style,
          ...(layer.textColor !== undefined ? { colorOverride: layer.textColor } : {}),
        });
      }
    }

    for (const prevId of activeVideoIdsRef.current) {
      if (!nextActiveVideos.has(prevId)) {
        const prev = sources.getVideo(prevId);
        if (prev && !prev.element.paused) prev.element.pause();
      }
    }
    activeVideoIdsRef.current = nextActiveVideos;

    drawLayers(ctx, { width: targetW, height: targetH }, [...sceneItems, ...items]);
  }, [project, playhead, playing, width, height, sources, sceneFrames]);

  useEffect(() => {
    if (playing) return;
    for (const id of activeVideoIdsRef.current) {
      const vid = sources.getVideo(id);
      if (vid && !vid.element.paused) vid.element.pause();
    }
  }, [playing, sources]);

  return <canvas ref={canvasRef} className="pointer-events-none absolute inset-0 h-full w-full" />;
}
