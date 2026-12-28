import { describe, expect, it } from 'vitest';
import { attachRecorder, buildReport, createEventLog, describeWheel } from './recorder';

describe('gesture diagnostics log', () => {
  it('keeps the newest events but counts all of them', () => {
    const log = createEventLog(2);
    for (let i = 0; i < 5; i++)
      log.push({ at: i, kind: 'wheel', type: 'wheel', detail: String(i) });
    expect(log.events.map((e) => e.detail)).toEqual(['3', '4']);
    expect(log.counts.get('wheel')).toBe(5);
    log.clear();
    expect(log.events).toHaveLength(0);
    expect(log.counts.size).toBe(0);
  });

  it('describes a trackpad pinch as ctrl+wheel', () => {
    const s = describeWheel({
      deltaX: 0,
      deltaY: -3.456,
      deltaMode: 0,
      ctrlKey: true,
      defaultPrevented: true,
    });
    expect(s).toBe('dx=0 dy=-3.46 mode=0 ctrl=true meta=false prevented=true');
  });

  it('builds a pasteable report with zoom, settings and events', () => {
    const log = createEventLog(10);
    log.push({ at: 12.4, kind: 'wheel', type: 'wheel', detail: 'dy=-3' });
    const text = buildReport(
      {
        canvasZoom: 1.5,
        page: { dpr: 1.25, innerWidth: 1440, innerHeight: 900, visualScale: 1, userAgent: 'UA' },
        webview: { isPinchZoomEnabled: false, zoomFactor: null },
      },
      log,
    );
    expect(text).toContain('canvas zoom: 150%');
    expect(text).toContain('visualViewport.scale=1');
    expect(text).toContain('isPinchZoomEnabled: false');
    expect(text).toContain('zoomFactor: n/a');
    expect(text).toContain('wheel: 1');
    expect(text).toContain('+12ms wheel dy=-3');
  });

  it('records wheel events while attached and nothing after it is stopped', () => {
    const target = new EventTarget() as unknown as Window;
    const log = createEventLog(10);
    let notified = 0;
    const stop = attachRecorder(
      target,
      log,
      () => notified++,
      () => 0,
    );
    const wheel = Object.assign(new Event('wheel'), {
      deltaX: 0,
      deltaY: 1,
      deltaMode: 0,
      ctrlKey: true,
    });
    target.dispatchEvent(wheel);
    expect(log.counts.get('wheel')).toBe(1);
    expect(notified).toBe(1);
    stop();
    target.dispatchEvent(wheel);
    expect(log.counts.get('wheel')).toBe(1);
  });

  it('ignores mouse hover moves but keeps touch moves', () => {
    const target = new EventTarget() as unknown as Window;
    const log = createEventLog(10);
    attachRecorder(
      target,
      log,
      () => {},
      () => 0,
    );
    const move = (pointerType: string) =>
      Object.assign(new Event('pointermove'), {
        pointerType,
        pointerId: 1,
        clientX: 1,
        clientY: 2,
        isPrimary: true,
      });
    target.dispatchEvent(move('mouse'));
    target.dispatchEvent(move('touch'));
    expect(log.counts.get('pointermove')).toBe(1);
  });
});
