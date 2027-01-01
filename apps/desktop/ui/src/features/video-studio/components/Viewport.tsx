import type { VideoProject } from '@archa/bindings';
import { AlertTriangle } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { readVideoAsset } from '../api/videoApi';
import { fitRect } from '../engine/aspect';
import { cameraAt } from '../engine/camera/index';
import { compositionDuration, sceneAt } from '../engine/clips/index';
import { planFrame, sceneNeedsSnapshot } from '../engine/compose/index';
import { SandboxHost } from '../engine/sandbox/SandboxHost';
import { useLayerSources } from '../hooks/useLayerSources';
import { advancePlayhead, paramsFromShot } from '../state/playhead';
import { loadShotInto } from '../state/shotLoader';
import { useStudioStore } from '../state/studioStore';
import { OverlayCanvas, type SceneFrame } from './viewport/OverlayCanvas';

export interface ViewportProps {
  project: VideoProject;
  playhead: number;
  playing: boolean;
}

const FRAME_PADDING = 24;

export function Viewport({ project, playhead, playing }: ViewportProps) {
  const outerRef = useRef<HTMLDivElement | null>(null);
  const stageRef = useRef<HTMLDivElement | null>(null);
  const sandboxMountRef = useRef<HTMLDivElement | null>(null);
  const hostRef = useRef<SandboxHost | null>(null);
  const loadedKeyRef = useRef<string | null>(null);
  const [boxSize, setBoxSize] = useState({ width: 0, height: 0 });
  const [hostReady, setHostReady] = useState(false);
  const [sceneError, setSceneError] = useState<string | null>(null);
  const [deterministic, setDeterministic] = useState<boolean>(true);
  const layerSources = useLayerSources(project);
  const [sceneFrames, setSceneFrames] = useState<SceneFrame[]>([]);
  const sceneFramesRef = useRef<SceneFrame[]>([]);

  const rect =
    boxSize.width > 0 && boxSize.height > 0
      ? fitRect(project.spec.aspect, boxSize.width, boxSize.height, FRAME_PADDING)
      : { x: 0, y: 0, width: 0, height: 0 };

  useEffect(() => {
    const el = outerRef.current;
    if (!el) return;
    const observer = new ResizeObserver((entries) => {
      const entry = entries[0];
      if (!entry) return;
      const { width, height } = entry.contentRect;
      setBoxSize({ width, height });
    });
    observer.observe(el);
    return () => observer.disconnect();
  }, []);

  useEffect(() => {
    const parent = sandboxMountRef.current;
    if (!parent) return;
    let disposed = false;
    let unsubError: (() => void) | null = null;
    void SandboxHost.create({
      parent,
      width: Math.max(1, Math.round(parent.clientWidth || 640)),
      height: Math.max(1, Math.round(parent.clientHeight || 360)),
      pixelRatio: window.devicePixelRatio || 1,
      visible: true,
    }).then(
      (host) => {
        if (disposed) {
          host.dispose();
          return;
        }
        hostRef.current = host;
        loadedKeyRef.current = null;
        unsubError = host.onError((message) => setSceneError(message));
        setHostReady(true);
      },
      (err: unknown) => {
        if (!disposed) setSceneError(err instanceof Error ? err.message : String(err));
      },
    );
    return () => {
      disposed = true;
      setHostReady(false);
      unsubError?.();
      hostRef.current?.dispose();
      hostRef.current = null;
      loadedKeyRef.current = null;
    };
  }, []);

  useEffect(() => {
    const host = hostRef.current;
    if (!hostReady || !host || rect.width <= 0 || rect.height <= 0) return;
    host.resize(Math.max(1, Math.round(rect.width)), Math.max(1, Math.round(rect.height)));
  }, [hostReady, rect.width, rect.height]);

  const currentScene = sceneAt(project.spec, playhead);
  const currentShot = currentScene?.shot ?? null;
  const currentCode = currentShot ? (project.scenes[currentShot.id] ?? '') : '';

  /** Makes the sandbox hold `shot`'s code, reloading only when something it depends on changed. */
  const ensureShotLoaded = async (
    host: SandboxHost,
    targetProject: VideoProject,
    shot: VideoProject['spec']['shots'][number],
  ) => {
    const code = targetProject.scenes[shot.id] ?? '';
    const loadKey = `${targetProject.spec.id}:${shot.id}:${shot.duration}:${code}:${JSON.stringify(shot.params)}`;
    if (loadedKeyRef.current === loadKey) return;
    loadedKeyRef.current = loadKey;
    setSceneError(null);
    await loadShotInto(host, shot, code, (file) => readVideoAsset(targetProject.spec.id, file));
    setDeterministic(await host.probe());
  };

  const publishSceneFrames = (frames: SceneFrame[]) => {
    for (const old of sceneFramesRef.current) old.bitmap.close();
    sceneFramesRef.current = frames;
    setSceneFrames(frames);
  };

  const renderAtTime = async (host: SandboxHost, targetProject: VideoProject, t: number) => {
    const plan = planFrame(targetProject.spec, t);
    const first = plan.scenes[0];
    if (!first) {
      if (sceneFramesRef.current.length > 0) publishSceneFrames([]);
      return;
    }
    // Styled layers and transitions go through a snapshot so `drawLayers` applies them (as in the export);
    // a plain scene stays live in the iframe.
    const composed = plan.scenes.some((layer) => sceneNeedsSnapshot(layer, plan));
    const frames: SceneFrame[] = [];
    for (const layer of composed ? plan.scenes : [first]) {
      const shot = targetProject.spec.shots.find((s) => s.id === layer.clip.shotId);
      if (!shot) continue;
      await ensureShotLoaded(host, targetProject, shot);
      const args = {
        t: layer.sourceT,
        pose: cameraAt(shot.camera, layer.sourceT, shot.duration),
        params: { ...paramsFromShot(shot), ...layer.params },
      };
      if (!composed) {
        await host.render(args);
        continue;
      }
      const buffer = await host.snapshot({ ...args, mime: 'image/jpeg', quality: 0.95 });
      frames.push({ layer, bitmap: await createImageBitmap(new Blob([buffer])) });
    }
    publishSceneFrames(frames);
  };

  useEffect(() => {
    const host = hostRef.current;
    if (!hostReady || !host || playing || !currentShot) return;
    void renderAtTime(host, project, playhead).catch((err: unknown) => {
      setSceneError(err instanceof Error ? err.message : String(err));
    });
  }, [hostReady, playing, project, playhead, currentShot, currentCode, rect.width, rect.height]);

  useEffect(() => {
    const host = hostRef.current;
    if (!hostReady || !host || !playing) return;
    let cancelled = false;
    let rafId = 0;
    let lastNow = performance.now();
    let inFlight = false;

    const tick = (now: number) => {
      if (cancelled) return;
      const dt = (now - lastNow) / 1000;
      lastNow = now;
      const state = useStudioStore.getState();
      if (!state.project || !state.playing) return;
      const total = compositionDuration(state.project.spec);
      const next = advancePlayhead(state.playhead, dt, total);
      useStudioStore.setState({ playhead: next.playhead, playing: next.playing });
      if (!inFlight) {
        inFlight = true;
        void renderAtTime(host, state.project, next.playhead)
          .catch((err: unknown) => setSceneError(err instanceof Error ? err.message : String(err)))
          .finally(() => {
            inFlight = false;
          });
      }
      if (next.playing) rafId = requestAnimationFrame(tick);
    };
    rafId = requestAnimationFrame(tick);
    return () => {
      cancelled = true;
      cancelAnimationFrame(rafId);
    };
  }, [hostReady, playing]);

  return (
    <div
      ref={outerRef}
      className="relative flex min-h-0 flex-1 items-center justify-center overflow-hidden rounded-xl border border-line bg-panel-2"
    >
      <div
        ref={stageRef}
        style={{
          width: rect.width > 0 ? rect.width : undefined,
          height: rect.height > 0 ? rect.height : undefined,
        }}
        className="relative overflow-hidden rounded-lg border border-line bg-black shadow-lg"
      >
        <div
          ref={sandboxMountRef}
          style={{ visibility: currentScene && sceneFrames.length === 0 ? 'visible' : 'hidden' }}
          className="h-full w-full"
        />
        <OverlayCanvas
          project={project}
          playhead={playhead}
          playing={playing}
          width={rect.width}
          height={rect.height}
          sources={layerSources}
          sceneFrames={sceneFrames}
        />
      </div>
      {!deterministic && !sceneError && (
        <div
          role="status"
          className="absolute left-3 top-3 flex items-center gap-1.5 rounded-lg border border-amber-500/40 bg-amber-500/15 px-2.5 py-1 text-[11px] text-amber-200"
        >
          <AlertTriangle className="h-3.5 w-3.5 shrink-0" />
          <span>Scene may not be deterministic across renders.</span>
        </div>
      )}
      {layerSources.errors.length > 0 && (
        <div
          role="status"
          className="absolute right-3 top-3 max-w-xs rounded-lg border border-amber-500/40 bg-panel/90 px-2.5 py-1 text-[11px] text-amber-200 shadow"
        >
          Some overlay media failed to load: {layerSources.errors[0]}
        </div>
      )}
      {sceneError && (
        <div
          role="alert"
          className="absolute inset-x-4 bottom-4 max-h-32 overflow-auto rounded-xl border border-red-500/50 bg-panel/95 p-3 text-[12px] text-red-300 shadow-lg"
        >
          <div className="mb-1 font-semibold text-red-200">Scene error</div>
          <pre className="whitespace-pre-wrap font-mono text-[11px]">{sceneError}</pre>
        </div>
      )}
    </div>
  );
}
