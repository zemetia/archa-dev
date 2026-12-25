import { applyOps } from '@archa/core';
import type { Op } from '@archa/schema';
import { Profiler, StrictMode, useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { Canvas } from '../src/legacy/canvas/Canvas';
import { useStore } from '../src/legacy/lib/store';
import { SlidesPanel } from '../src/legacy/ui/SlidesPanel';
import { cacheProbe, thumbCounter } from './cache-probe';
import '../src/legacy/styles.css';
import { layoutCounter } from './core-counted';
import { buildFixture, SLIDE_W } from './fixture';

/**
 * Canvas drag bench. Mounts the real <Canvas/> over a 12-slide fixture with a stub core client,
 * drives synthetic pointer events at a fixed rate and reports frame times, React commits,
 * `rev` bumps, bitmap-cache counters and runLayout calls. Run it in a real browser (GPU/Chromium
 * matter): `pnpm --filter @archa/desktop-ui bench`, then open /bench/index.html?auto=1.
 * Result lands in `window.__benchResult` (and as JSON in #result).
 */

const W = 1440;
const H = 810;
let probeRenders = 0;
let canvasCommits = 0;
let panelCommits = 0;
let panelRenderMs = 0;
let longTaskMs = 0;
try { new PerformanceObserver((l) => { for (const e of l.getEntries()) longTaskMs += e.duration; }).observe({ entryTypes: ['longtask'] }); } catch { /* unsupported */ }
const Q = new URLSearchParams(location.search);
const SLIDES = Number(Q.get('slides') ?? 12);
const SUITE = Q.get('suite') ?? 'drag';
const PAN_PX = Number(Q.get('panpx') ?? 120);
const setPanel: { fn: (v: boolean) => void } = { fn: () => {} };
/** Start times of each full repaint of the content canvas (the canvas clears it with one fillRect per redraw). */
const redrawStamps: number[] = [];
{
  const orig = CanvasRenderingContext2D.prototype.fillRect;
  CanvasRenderingContext2D.prototype.fillRect = function (
    x: number,
    y: number,
    w: number,
    h: number,
  ) {
    if (
      this.canvas instanceof HTMLCanvasElement &&
      this.canvas.dataset.layer === undefined &&
      w === this.canvas.width &&
      h === this.canvas.height &&
      this.canvas === document.querySelector('#wrap canvas')
    )
      redrawStamps.push(performance.now());
    orig.call(this, x, y, w, h);
  };
}

/** Stands in for every other component that subscribes to `rev` (layers panel, inspector...). */
function RevProbe() {
  useStore((s) => s.rev);
  probeRenders++;
  return null;
}

const nextFrame = () => new Promise<number>((r) => requestAnimationFrame(r));
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
const cacheReset = () => {
  /* counters are diffed per scenario; entries of the previous doc are keyed by node id and rebuilt */
};
const pct = (xs: number[], p: number) => {
  const s = [...xs].sort((a, b) => a - b);
  return s[Math.min(s.length - 1, Math.floor(s.length * p))] ?? 0;
};

type Scenario = {
  name: string;
  kind: 'move' | 'resize' | 'rotate' | 'zoom' | 'pan';
  perFrame: number;
  seconds: number;
  panel?: boolean;
  zoom?: number;
};
type Result = Record<string, number | string>;

async function runScenario(sc: Scenario): Promise<Result> {
  // Fresh document per scenario so one drag never starts from another's end state (a drop can re-parent the card).
  const fx = buildFixture(SLIDES);
  const dragId = fx.dragId;
  useStore.setState((s) => ({ doc: fx.doc, rev: s.rev + 1, selection: [] }));
  cacheReset();
  const wrap = document.getElementById('wrap')!;
  const canvases = wrap.querySelectorAll('canvas');
  const target = canvases[1]!; // overlay canvas receives the pointer events like in the app
  const cam = { zoom: sc.zoom ?? 0.5, x: 40, y: 80 };
  useStore.setState({ camera: cam, selection: [], hover: null, tool: 'select' });
  setPanel.fn(!!sc.panel);
  await sleep(sc.panel ? 1200 : 300);
  const d = fx.doc;
  const n = d.worldBounds(dragId);
  const sx = (wx: number) => wx * cam.zoom + cam.x;
  const sy = (wy: number) => wy * cam.zoom + cam.y;
  const fire = (type: string, x: number, y: number, extra: PointerEventInit = {}) =>
    target.dispatchEvent(
      new PointerEvent(type, {
        bubbles: true,
        cancelable: true,
        pointerId: 1,
        clientX: x,
        clientY: y,
        button: 0,
        buttons: type === 'pointerup' ? 0 : 1,
        ...extra,
      }),
    );

  // Start on the card (move/rotate/resize all begin from a press on or at its handles).
  const startWx = n.x + (sc.kind === 'resize' ? n.width : n.width / 2);
  const startWy = n.y + (sc.kind === 'resize' ? n.height : n.height / 2);
  let px = sx(startWx),
    py = sy(startWy);
  if (sc.kind === 'rotate') {
    // rotate knob sits above the selection; select first, then press on it
    const { rotateHandlePoint } = await import('../src/legacy/lib/geometry');
    useStore.setState({ selection: [dragId] });
    await sleep(100);
    const k = rotateHandlePoint(d, dragId, cam.zoom);
    px = sx(k.x);
    py = sy(k.y);
  } else if (sc.kind === 'resize') {
    useStore.setState({ selection: [dragId] });
    await sleep(100);
  }

  (window as unknown as { __phase: string }).__phase = sc.name;
  const revBefore = useStore.getState().rev;
  const cacheBefore = cacheProbe();
  thumbCounter.encodes = 0;
  panelCommits = 0;
  const layoutBefore = { ...layoutCounter };
  probeRenders = 0;
  canvasCommits = 0;
  redrawStamps.length = 0;
  const frameTimes: number[] = [];
  const handlerTimes: number[] = [];
  let revBumps = 0;
  const unsub = useStore.subscribe((s, p) => {
    if (s.rev !== p.rev) revBumps++;
  });

  const pointerKind = sc.kind !== 'zoom' && sc.kind !== 'pan';
  if (pointerKind) fire('pointerdown', px, py);
  const frames = Math.round(sc.seconds * 60);
  const before = d.require(dragId);
  const geo = (q: typeof before) => `x${q.x} y${q.y} w${q.width} h${q.height} r${q.rotation}`;
  const geoBefore = geo(before);
  let last = await nextFrame();
  const r0 = last;
  let nextEmit = performance.now();
  for (let f = 1; f <= frames; f++) {
    // Headless Chrome is not vsync-capped: hold the emit rate at 60 Hz (16.67 ms) like a real mouse.
    while (performance.now() < nextEmit) await nextFrame();
    nextEmit += 1000 / 60;
    const tickStart = performance.now();
    for (let k = 1; k <= sc.perFrame; k++) {
      const t = (f - 1 + k / sc.perFrame) / frames;
      // 360 screen px right and 140 down over the run, with a small wobble.
      const x = px + 360 * t,
        y = py + 140 * Math.sin(t * Math.PI);
      const t0 = performance.now();
      if (sc.kind === 'zoom') {
        // ctrl+wheel: zoom in for the first half, out for the second (around the viewport centre)
        target.dispatchEvent(
          new WheelEvent('wheel', {
            bubbles: true,
            cancelable: true,
            ctrlKey: true,
            deltaY: ((t < 0.5 ? -1 : 1) * 15) / sc.perFrame,
            clientX: 720,
            clientY: 400,
          }),
        );
      } else if (sc.kind === 'pan') {
        target.dispatchEvent(
          new WheelEvent('wheel', {
            bubbles: true,
            cancelable: true,
            deltaX: PAN_PX / sc.perFrame,
            deltaY: 0,
            clientX: 720,
            clientY: 400,
          }),
        );
      } else fire('pointermove', x, y, sc.kind === 'rotate' ? { shiftKey: false } : {});
      handlerTimes.push(performance.now() - t0);
    }
    // Runs after the canvas' own rAF redraw of this tick: tick cost = event handling + React + paint callback.
    await nextFrame();
    const now = performance.now();
    frameTimes.push(now - tickStart);
    last = now;
  }
  unsub();
  const dragMs = last - r0;
  const geoDuring = geo(d.require(dragId));
  if (pointerKind) fire('pointerup', px + 360, py);
  await sleep(250);
  await nextFrame();

  const cacheAfter = cacheProbe();
  const gaps = redrawStamps.slice(1).map((t, i) => t - redrawStamps[i]!);
  const out: Result = {
    redraws: redrawStamps.length,
    redrawGapP95Ms: +pct(gaps, 0.95).toFixed(1),
    redrawGapMaxMs: +Math.max(0, ...gaps).toFixed(1),
    scenario: sc.name,
    moveEvents: frames * sc.perFrame,
    thumbEncodes: thumbCounter.encodes,
    panelCommits,
    camAfter: `z${useStore.getState().camera.zoom.toFixed(2)} x${Math.round(useStore.getState().camera.x)}`,
    frameP50Ms: +pct(frameTimes, 0.5).toFixed(2),
    frameP95Ms: +pct(frameTimes, 0.95).toFixed(2),
    frameMaxMs: +Math.max(...frameTimes).toFixed(2),
    effectiveFps: +(frames / (dragMs / 1000)).toFixed(1),
    sample: 'tickMs = dispatch to end of that frame callback',
    handlerP95Ms: +pct(handlerTimes, 0.95).toFixed(3),
    handlerTotalMs: +handlerTimes.reduce((a, b) => a + b, 0).toFixed(1),
    revBumpsDuringDragAndDrop: revBumps,
    revSubscriberRenders: probeRenders,
    canvasCommits,
    cacheHits: cacheAfter.hits - cacheBefore.hits,
    cacheMisses: cacheAfter.misses - cacheBefore.misses,
    cacheEvictions:
      cacheAfter.evictions === undefined
        ? 'n/a'
        : cacheAfter.evictions - (cacheBefore.evictions ?? 0),
    cacheEntries: cacheAfter.entries,
    cacheMb: cacheAfter.mb,
    runLayoutCalls: layoutCounter.calls - layoutBefore.calls,
    runLayoutIncremental: layoutCounter.incrementalCalls - layoutBefore.incrementalCalls,
    runLayoutMs: +(layoutCounter.totalMs - layoutBefore.totalMs).toFixed(2),
    runLayoutNodesVisited: layoutCounter.nodesVisited - layoutBefore.nodesVisited,
    geoBefore,
    geoDuring,
    geoAfter: geo(useStore.getState().doc!.require(dragId)),
    revEndMinusStart: useStore.getState().rev - revBefore,
  };
  return out;
}

/** Open/close the Slides panel (a rev subscriber with virtualized thumbnails) repeatedly. */
async function runPanelToggle(cycles = 8): Promise<Result> {
  const fx = buildFixture(SLIDES);
  useStore.setState((s) => ({
    doc: fx.doc,
    rev: s.rev + 1,
    selection: [],
    camera: { zoom: 0.5, x: 40, y: 80 },
  }));
  setPanel.fn(false);
  await sleep(300);
  probeRenders = 0;
  panelCommits = 0;
  thumbCounter.encodes = 0;
  panelRenderMs = 0; longTaskMs = 0;
  const c0 = cacheProbe();
  (window as unknown as { __phase: string }).__phase = 'toggle';
  const openMs: number[] = [];
  const t00 = performance.now();
  for (let i = 0; i < cycles; i++) {
    const t0 = performance.now();
    setPanel.fn(true);
    await nextFrame();
    await nextFrame();
    openMs.push(performance.now() - t0);
    await sleep(600);
    setPanel.fn(false);
    await sleep(200);
  }
  const c1 = cacheProbe();
  return {
    scenario: `panel open/close x${cycles}`,
    frameP95Ms: +pct(openMs, 0.95).toFixed(2),
    frameP50Ms: +pct(openMs, 0.5).toFixed(2),
    frameMaxMs: +Math.max(...openMs).toFixed(2),
    sample: 'frame = setPanel(true) to 2nd rAF',
    openMsList: openMs.map((m) => Math.round(m)).join(','),
    totalMs: +(performance.now() - t00).toFixed(0),
    revSubscriberRenders: probeRenders,
    panelCommits,
    panelRenderMs: +panelRenderMs.toFixed(1),
    longTaskMs: +longTaskMs.toFixed(0),
    thumbEncodes: thumbCounter.encodes,
    cacheHits: c1.hits - c0.hits,
    cacheMisses: c1.misses - c0.misses,
  };
}

async function runAll(): Promise<Result[]> {
  const results: Result[] = [];
  const scenarios: Scenario[] =
    SUITE === 'panel'
      ? []
      : SUITE === 'over'
      ? [
          // Over-budget variant: many slides at dpr 2 and zoom 1 (one bitmap ~33 MB each); a fast pan visits ~20+ of them.
          { name: 'pan sweep (over budget)', kind: 'pan', perFrame: 1, seconds: 2, zoom: 1 },
          { name: 'move 2s @60Hz (dpr2 zoom1)', kind: 'move', perFrame: 1, seconds: 2, zoom: 1 },
        ]
      : SUITE === 'view'
        ? [
            { name: 'zoom in/out 2s', kind: 'zoom', perFrame: 1, seconds: 2 },
            { name: 'pan 2s', kind: 'pan', perFrame: 1, seconds: 2 },
            { name: 'pan 2s (panel open)', kind: 'pan', perFrame: 1, seconds: 2, panel: true },
            {
              name: 'move 2s @60Hz (panel open)',
              kind: 'move',
              perFrame: 1,
              seconds: 2,
              panel: true,
            },
            {
              name: 'resize 2s @60Hz (panel open)',
              kind: 'resize',
              perFrame: 1,
              seconds: 2,
              panel: true,
            },
          ]
        : [
            { name: 'move 2s @60Hz', kind: 'move', perFrame: 1, seconds: 2 },
            { name: 'move 2s @180Hz', kind: 'move', perFrame: 3, seconds: 2 },
            { name: 'resize 2s @60Hz', kind: 'resize', perFrame: 1, seconds: 2 },
            { name: 'resize 2s @180Hz', kind: 'resize', perFrame: 3, seconds: 2 },
            { name: 'rotate 2s @60Hz', kind: 'rotate', perFrame: 1, seconds: 2 },
            { name: 'rotate 2s @180Hz', kind: 'rotate', perFrame: 3, seconds: 2 },
          ];
  // Warm-up (image decode, fonts, bitmap cache) so the first scenario is not a cold start.
  await runScenario({ name: 'warmup', kind: 'move', perFrame: 1, seconds: 1 });
  const only = Q.get('only');
  for (const sc of scenarios) {
    if (only && !sc.name.includes(only)) continue;
    results.push(await runScenario(sc));
    await sleep(500);
  }
  if (!Q.get('only') && (SUITE === 'view' || SUITE === 'panel')) results.push(await runPanelToggle());
  return results;
}

function stubClient() {
  const doApply = (params: { ops: Op[] }) => {
    const { doc } = useStore.getState();
    if (!doc) return;
    // Mirrors the `doc.applied` echo handler in store.ts.
    applyOps(doc, params.ops);
    doc.revision += 1;
    useStore.setState((s) => ({ rev: s.rev + 1 }));
  };
  return {
    call: async (method: string, params: { ops: Op[] }) => {
      if (method === 'doc.apply') doApply(params);
      return true;
    },
    on: () => {},
  } as never;
}

function Bench() {
  const [panel, setPanelState] = useState(false);
  setPanel.fn = setPanelState;
  useEffect(() => {
    const fx = buildFixture(SLIDES);
    (window as unknown as { __fx: typeof fx }).__fx = fx;
    Element.prototype.setPointerCapture = () => {}; // synthetic pointer ids cannot be captured
    useStore.setState({
      doc: fx.doc,
      activeDocId: 'bench',
      client: stubClient(),
      rev: 1,
      camera: { zoom: 0.5, x: 40, y: 80 },
      selection: [],
    });
    (window as unknown as { __bench: unknown }).__bench = {
      run: runAll,
      fixture: fx,
      slideWidth: SLIDE_W,
    };
    if (new URLSearchParams(location.search).has('auto')) {
      void sleep(1500)
        .then(runAll)
        .then((r) => {
          (window as unknown as { __benchResult: unknown }).__benchResult = r;
          document.getElementById('result')!.textContent = JSON.stringify(r, null, 1);
        });
    }
  }, []);
  return (
    <>
      <div id="wrap" style={{ position: 'relative', width: W, height: H }}>
        <Profiler
          id="canvas"
          onRender={() => {
            canvasCommits++;
          }}
        >
          <Canvas />
        </Profiler>
      </div>
      {panel && (
        <div
          style={{
            position: 'absolute',
            left: W + 20,
            top: 0,
            width: 300,
            height: H,
            overflow: 'auto',
          }}
          className="flex flex-col"
        >
          <Profiler
            id="panel"
            onRender={(_id, _ph, d) => {
              panelCommits++;
              panelRenderMs += d;
            }}
          >
            <SlidesPanel />
          </Profiler>
        </div>
      )}
      <RevProbe />
      <pre id="result" style={{ color: '#ddd', font: '12px monospace' }} />
    </>
  );
}

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <Bench />
  </StrictMode>,
);
