import { describe, expect, it } from 'vitest';
import { detectPlatform } from './detect';

describe('detectPlatform', () => {
  it('detects Tauri by its internals object', () => {
    expect(detectPlatform({ __TAURI_INTERNALS__: {} })).toBe('tauri');
  });
  it('detects Electron by the preload bridge', () => {
    expect(detectPlatform({ archa: {} })).toBe('electron');
  });
  it('falls back to web', () => {
    expect(detectPlatform({})).toBe('web');
    expect(detectPlatform(undefined)).toBe('web');
  });
});
