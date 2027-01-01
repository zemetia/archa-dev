import { describe, expect, it } from 'vitest';
import {
  clamp,
  fitZoom,
  formatTimecode,
  pxToTime,
  rulerTicks,
  snapToFrame,
  timeToPx,
} from './geometry';

describe('timeline geometry', () => {
  it('converts between time and pixels', () => {
    expect(timeToPx(2.5, 100)).toBe(250);
    expect(pxToTime(250, 100)).toBe(2.5);
    expect(timeToPx(-5, 100)).toBe(0);
    expect(pxToTime(-50, 100)).toBe(0);
  });

  it('clamps values safely', () => {
    expect(clamp(5, 10, 20)).toBe(10);
    expect(clamp(25, 10, 20)).toBe(20);
    expect(clamp(15, 10, 20)).toBe(15);
    expect(clamp(Number.NaN, 10, 20)).toBe(10);
  });

  it('computes fitZoom within bounds', () => {
    expect(fitZoom(10, 1024)).toBeCloseTo(100, 1);
    expect(fitZoom(1000, 500)).toBe(10);
    expect(fitZoom(0.1, 500)).toBe(600);
    expect(fitZoom(0, 500)).toBe(80);
  });

  it('snaps to frame boundaries and formats timecode', () => {
    expect(snapToFrame(1.01, 30)).toBeCloseTo(1.0, 5);
    expect(snapToFrame(1.033, 30)).toBeCloseTo(31 / 30, 5);
    expect(formatTimecode(0, 30)).toBe('00:00.00');
    expect(formatTimecode(65.5, 30)).toBe('01:05.15');
  });

  it('adapts ruler ticks to zoom level', () => {
    const zoomedOut = rulerTicks(10, 0, 30).filter((t) => t.major);
    expect((zoomedOut[1]?.time ?? 0) - (zoomedOut[0]?.time ?? 0)).toBe(10);

    const mid = rulerTicks(80, 0, 10).filter((t) => t.major);
    expect((mid[1]?.time ?? 0) - (mid[0]?.time ?? 0)).toBe(1);

    const zoomedIn = rulerTicks(500, 0, 2).filter((t) => t.major);
    expect((zoomedIn[1]?.time ?? 0) - (zoomedIn[0]?.time ?? 0)).toBeCloseTo(0.25, 4);
    expect(zoomedIn.every((t) => t.label.length > 0)).toBe(true);
  });
});
