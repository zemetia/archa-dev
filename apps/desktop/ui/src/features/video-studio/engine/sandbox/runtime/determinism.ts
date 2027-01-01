const BLOCKED_GLOBALS = [
  'fetch',
  'XMLHttpRequest',
  'WebSocket',
  'importScripts',
  'Worker',
  'localStorage',
  'sessionStorage',
  'indexedDB',
] as const;

let guardsInstalled = false;

function defineConstant(target: object, key: string, value: unknown): void {
  try {
    Object.defineProperty(target, key, {
      value,
      writable: false,
      configurable: true,
    });
  } catch {
    // Ignore read-only properties on locked host environments.
  }
}

/** mulberry32 with a fixed seed: the same sequence on every load of the sandbox. */
function fixedSeedRandom(): () => number {
  let state = 0x9e3779b9;
  return () => {
    state = (state + 0x6d2b79f5) | 0;
    let t = Math.imul(state ^ (state >>> 15), 1 | state);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function throwBlocked(name: string, hint?: string): () => never {
  return () => {
    throw new Error(hint ?? `${name} is disabled inside the deterministic video sandbox.`);
  };
}

/**
 * Shadows non-deterministic and network/storage globals before untrusted scene code runs.
 * Call only after three.js and the runtime have captured the references they need.
 */
export function installSandboxGuards(): void {
  if (guardsInstalled) return;
  guardsInstalled = true;

  defineConstant(Date, 'now', () => 0);
  if (typeof performance !== 'undefined') {
    defineConstant(performance, 'now', () => 0);
  }
  // three.js itself calls Math.random (UUIDs), so it cannot throw. It becomes a fixed-seed sequence: nothing visible
  // depends on it, and scene code that names it is refused before it is stored (scene-rules.json).
  defineConstant(Math, 'random', fixedSeedRandom());

  const scope = globalThis as Record<string, unknown>;
  defineConstant(scope, 'requestAnimationFrame', throwBlocked('requestAnimationFrame'));
  defineConstant(scope, 'setTimeout', throwBlocked('setTimeout'));
  defineConstant(scope, 'setInterval', throwBlocked('setInterval'));

  for (const name of BLOCKED_GLOBALS) {
    defineConstant(scope, name, undefined);
  }
}

/**
 * Computes a fast FNV-1a hash over a downsampled readPixels buffer of the WebGL canvas.
 */
export function hashCanvasPixels(
  gl: WebGLRenderingContext | WebGL2RenderingContext,
  width: number,
  height: number,
): number {
  const w = Math.max(1, Math.floor(width));
  const h = Math.max(1, Math.floor(height));
  const pixels = new Uint8Array(w * h * 4);
  gl.readPixels(0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, pixels);

  // Sample roughly ~16k pixels across the frame for fast deterministic comparison.
  const stride = Math.max(1, Math.floor(pixels.length / (4 * 16384))) * 4;
  let hash = 0x811c9dc5;
  for (let i = 0; i < pixels.length; i += stride) {
    hash ^= pixels[i] ?? 0;
    hash = Math.imul(hash, 0x01000193);
    hash ^= pixels[i + 1] ?? 0;
    hash = Math.imul(hash, 0x01000193);
    hash ^= pixels[i + 2] ?? 0;
    hash = Math.imul(hash, 0x01000193);
  }
  return hash >>> 0;
}
