import { MAX_ZOOM, MIN_ZOOM } from './constants';

export interface RulerTick {
  time: number;
  major: boolean;
  label: string;
}

export function clamp(value: number, min: number, max: number): number {
  if (!Number.isFinite(value)) return min;
  if (value <= min) return min;
  if (value >= max) return max;
  return value;
}

export function timeToPx(time: number, pxPerSecond: number): number {
  if (!Number.isFinite(time) || !Number.isFinite(pxPerSecond) || pxPerSecond <= 0) return 0;
  return Math.max(0, time) * pxPerSecond;
}

export function pxToTime(px: number, pxPerSecond: number): number {
  if (!Number.isFinite(px) || !Number.isFinite(pxPerSecond) || pxPerSecond <= 0) return 0;
  return Math.max(0, px) / pxPerSecond;
}

export function fitZoom(duration: number, viewportWidth: number, paddingPx = 24): number {
  const usable = Math.max(1, viewportWidth - paddingPx);
  if (!Number.isFinite(duration) || duration <= 0) return clamp(80, MIN_ZOOM, MAX_ZOOM);
  return clamp(usable / duration, MIN_ZOOM, MAX_ZOOM);
}

export function snapToFrame(time: number, fps: number): number {
  const safeFps = Number.isFinite(fps) && fps > 0 ? fps : 30;
  const safeTime = Number.isFinite(time) && time > 0 ? time : 0;
  return Math.round(safeTime * safeFps) / safeFps;
}

/** Formats seconds as `mm:ss.ff` using project fps. */
export function formatTimecode(seconds: number, fps: number): string {
  const safeFps = Math.max(1, Math.round(Number.isFinite(fps) && fps > 0 ? fps : 30));
  const safe = Number.isFinite(seconds) && seconds > 0 ? seconds : 0;
  const totalFrames = Math.round(safe * safeFps);
  const ff = totalFrames % safeFps;
  const totalSecs = Math.floor(totalFrames / safeFps);
  const ss = totalSecs % 60;
  const mm = Math.floor(totalSecs / 60);
  return `${String(mm).padStart(2, '0')}:${String(ss).padStart(2, '0')}.${String(ff).padStart(2, '0')}`;
}

const MAJOR_STEPS = [0.1, 0.25, 0.5, 1, 2, 5, 10];
const MIN_MAJOR_LABEL_PX = 64;

function pickMajorStep(pxPerSecond: number): number {
  for (const step of MAJOR_STEPS) {
    if (step * pxPerSecond >= MIN_MAJOR_LABEL_PX) {
      return step;
    }
  }
  return MAJOR_STEPS[MAJOR_STEPS.length - 1] ?? 10;
}

function formatTickLabel(seconds: number, step: number): string {
  if (step < 1) {
    const mins = Math.floor(seconds / 60);
    const secs = seconds % 60;
    const dec = step < 0.25 ? 2 : 1;
    return `${mins}:${secs.toFixed(dec).padStart(dec + 3, '0')}`;
  }
  const total = Math.round(seconds);
  const mins = Math.floor(total / 60);
  const secs = total % 60;
  return `${mins}:${String(secs).padStart(2, '0')}`;
}

/**
 * Generates major and minor ruler ticks covering `[visibleStart, visibleEnd]`.
 * Adapts the step from `0.1s` to `10s` so labels never crowd.
 */
export function rulerTicks(
  pxPerSecond: number,
  visibleStart: number,
  visibleEnd: number,
): RulerTick[] {
  const safePx = Math.max(1, Number.isFinite(pxPerSecond) ? pxPerSecond : 80);
  const start = Math.max(0, Number.isFinite(visibleStart) ? visibleStart : 0);
  const end = Math.max(start, Number.isFinite(visibleEnd) ? visibleEnd : start);
  if (end <= start) return [];

  const majorStep = pickMajorStep(safePx);
  const subdivisions = majorStep >= 2 ? 2 : 4;
  const minorStep = majorStep / subdivisions;

  const firstIndex = Math.max(0, Math.floor(start / minorStep));
  const lastIndex = Math.ceil(end / minorStep);
  const ticks: RulerTick[] = [];

  for (let i = firstIndex; i <= lastIndex; i += 1) {
    const raw = i * minorStep;
    const time = Math.round(raw * 10000) / 10000;
    const major = i % subdivisions === 0;
    ticks.push({
      time,
      major,
      label: major ? formatTickLabel(time, majorStep) : '',
    });
  }
  return ticks;
}
