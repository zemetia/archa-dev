import { describe, expect, it } from 'vitest';
import {
  enterAction,
  offersClearQueue,
  primaryAction,
  type ComposerInput,
} from './composer-action';

const state = (over: Partial<ComposerInput>): ComposerInput => ({
  running: false,
  hasContent: false,
  queued: 0,
  ...over,
});

describe('composer actions', () => {
  it('idle: send', () => {
    expect(primaryAction(state({ hasContent: true }))).toBe('send');
    expect(enterAction(state({ hasContent: true }), false)).toBe('send');
  });

  it('running with text: Enter queues, Ctrl+Enter sends now', () => {
    const s = state({ running: true, hasContent: true });
    expect(enterAction(s, false)).toBe('queue');
    expect(enterAction(s, true)).toBe('send-now');
    expect(primaryAction(s)).toBe('send-now');
  });

  it('running with an empty editor: the button stops, Enter does nothing', () => {
    const s = state({ running: true });
    expect(primaryAction(s)).toBe('stop');
    expect(enterAction(s, false)).toBe('none');
    expect(enterAction(s, true)).toBe('none');
  });

  it('offers clear queue next to stop only while items wait', () => {
    expect(offersClearQueue(state({ running: true, queued: 2 }))).toBe(true);
    expect(offersClearQueue(state({ running: true }))).toBe(false);
    expect(offersClearQueue(state({ queued: 2 }))).toBe(false);
  });
});
