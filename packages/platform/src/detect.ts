import type { PlatformKind } from './adapter';

/** Pure so it can be tested: pass any object standing in for `window`. */
export function detectPlatform(win: object | undefined = globalThis): PlatformKind {
  if (win && '__TAURI_INTERNALS__' in win) return 'tauri';
  if (win && 'archa' in win) return 'electron';
  return 'web';
}
