# Scene Contract (`ctx` API & Validation Rules)

Every shot's scene code is a plain JavaScript snippet evaluated inside the Video Studio sandbox. It uses **three.js r188** via `ctx.THREE`. There are no imports, no exports, and no build step.

## Module shape

Define two global functions (`setup` is optional, `renderAt` is required):

```js
function setup(ctx) {
  // Build geometries, materials, lights, text, particles, and layers once.
  // Attach references to local/module variables or ctx.scene.userData.
}

function renderAt(t, ctx) {
  // Pure function of local shot time `t` (0 .. ctx.duration, in seconds).
  // Read ctx.params[key] here so sliders update live without rebuilding.
}
```

The validator accepts `function renderAt(`, `renderAt =`, or `renderAt=`, and rejects any code over **200,000 bytes** (`maxCodeBytes`).

## Forbidden tokens (enforced by `scene-rules.json`)

Comments (`//` and `/* */`) are stripped before checking, but any occurrence in code or strings is rejected:

- **Network & dynamic code:** `fetch(`, `XMLHttpRequest`, `WebSocket`, `EventSource`, `importScripts`, `import(`, `eval(`, `new Function`
- **Clocks & timers:** `Date.now`, `new Date`, `performance.now`, `requestAnimationFrame`, `setTimeout`, `setInterval`
- **Randomness:** `Math.random` (use `ctx.rand(n)` or `ctx.lib.noise(x, y, z)`)
- **Browser / host escapes:** `localStorage`, `sessionStorage`, `indexedDB`, `document.cookie`, `window.parent`, `window.top`, `postMessage`, `sendBeacon`, `navigator.`, `new Worker`

## Full `SceneContext` (`ctx`) API

| Property / Method | Type | Description |
|---|---|---|
| `ctx.THREE` | `typeof THREE` | three.js r188 namespace (`new ctx.THREE.Mesh(...)`, `Color`, `Vector3`, etc.). |
| `ctx.scene` | `THREE.Scene` | Root scene for this shot. Add all objects here. |
| `ctx.camera` | `THREE.PerspectiveCamera` | **Driven by the studio** from the shot's `camera` preset before every `renderAt`. Do not mutate its position, rotation, or FOV. |
| `ctx.renderer` | `THREE.WebGLRenderer` | WebGL renderer managed by the studio. Rarely needed directly. |
| `ctx.width` | `number` | Current viewport width in pixels. |
| `ctx.height` | `number` | Current viewport height in pixels. |
| `ctx.aspect` | `number` | `width / height`. May change at any time (e.g., 9:16 ↔ 16:9). Adapt layout dynamically. |
| `ctx.params` | `Record<string, number \| string>` | Live slider and color-picker values keyed by `ParamSpec.key`. **Read inside `renderAt`**, never cache in `setup`. |
| `ctx.duration` | `number` | Shot length in seconds. |
| `ctx.assets` | `Record<string, THREE.Texture>` | Loaded images keyed by `AssetRef.name`. |
| `ctx.rand(n)` | `(n: number) => number` | Stateless deterministic random in `[0, 1)`. Same `n` always yields the same number on every frame and export. |
| `ctx.post` | `PostSettings` | Post-processing controls applied by the sandbox after `renderAt`. |
| `ctx.lib` | `SceneLib` | Built-in helpers for text, particles, 2.5D layers, background, lighting, easing, math, and noise. |

## `ctx.post` (`PostSettings`)

```ts
interface PostSettings {
  bloom: {
    enabled: boolean;
    strength: number;   // typical: 0.15 - 0.8
    radius: number;     // typical: 0.2 - 0.6
    threshold: number;  // typical: 0.65 - 0.95
  };
  /** Depth of field follows the camera pose (focus, aperture); this only enables it. */
  dof: {
    enabled: boolean;
    maxBlur: number;    // typical: 0.005 - 0.02
  };
}
```

Use `ctx.post.bloom` for subtle luxury glow and emissive highlights. Enable `ctx.post.dof` when using the `rack-focus` camera preset. Never build a custom `EffectComposer`.

## `ctx.lib` (`SceneLib`)

### `ctx.lib.text3d(text, options?) => THREE.Object3D`

Creates a 3D text object centered around the origin.

```ts
interface Text3dOptions {
  size?: number;
  depth?: number;
  color?: string;
  bevel?: boolean;
  metalness?: number;
  roughness?: number;
}
```

### `ctx.lib.particles(options) => { object: THREE.Points; update: (t: number) => void }`

Creates a deterministic `THREE.Points` cloud whose positions are recomputed when you call `update(t)` inside `renderAt`.

```ts
interface ParticleOptions {
  count: number;
  size?: number;
  color?: string;
  /** Box the particles fill, half extents [x, y, z]. */
  spread?: [number, number, number];
  /** Called every frame: return [x, y, z] of particle `i` at time `t` (pure function of i, t, rand). */
  at: (i: number, t: number, rand: (n: number) => number) => [number, number, number];
}
```

### `ctx.lib.layer(asset, z, options?) => THREE.Mesh`

Creates a flat picture plane for 2.5D parallax. `z` is its depth (**negative = farther**); the plane is sized to fill the frame at `z = 0`.

```ts
layer(
  asset: string, // AssetRef.name from ctx.assets
  z: number,     // negative = behind subject, positive = in front
  options?: { scale?: number; x?: number; y?: number }
): THREE.Mesh
```

### `ctx.lib.background(top, bottom) => void`

Applies a soft vertical gradient behind the scene using two hex colors (`'#rrggbb'`).

### `ctx.lib.lightRig(options?) => THREE.Group`

Adds a key, fill, and rim light rig around the origin. Always add this (or explicit lights) — otherwise `MeshStandardMaterial` and `MeshPhysicalMaterial` render black.

```ts
lightRig(options?: {
  key?: string;
  fill?: string;
  rim?: string;
  intensity?: number;
}): THREE.Group
```

### Easing, math, and noise

- `ctx.lib.ease`: `'linear' | 'easeIn' | 'easeOut' | 'easeInOut' | 'cubic' | 'expo'` — each is `(x: number) => number`
- `ctx.lib.clamp(x, a, b) => number`
- `ctx.lib.lerp(a, b, x) => number`
- `ctx.lib.noise(x, y?, z?) => number` — smooth, deterministic value noise in 1D–3D

## World & coordinate conventions

| Constant | Value | Meaning |
|---|---|---|
| `HOME_POSITION` | `[0, 0, 6]` | Camera home position at `t = 0` |
| `HOME_TARGET` | `[0, 0, 0]` | Camera look-at target |
| `REFERENCE_VFOV` | `40` deg | Vertical FOV at `16:9` |
| `REFERENCE_RATIO` | `16 / 9` | Reference aspect ratio |
| `MAX_VFOV` | `100` deg | Hard cap for adapted vertical FOV |

Keep the hero subject **about 2 units tall** centered around `[0, 0, 0]`.

## Determinism rules

1. Scrubbing to `t = 2.4` directly must produce the **exact same pixels** as playing from `t = 0` to `t = 2.4`.
2. Never accumulate state across frames (`mesh.rotation.y += 0.01` is a bug). Always compute from `t`: `mesh.rotation.y = base + t * speed`.
3. Never cache `ctx.params[key]` inside `setup`. Read it in `renderAt` and update material colors, scales, glow, and speeds directly.
4. Keep object creation inside `setup`. In `renderAt`, only mutate transforms, uniforms, material properties, visibility, and `particles.update(t)`.

## Spec validation limits (`archa-video`)

- `id`, shot `id`, param `key`: letters, digits, `-`, and `_` only, 1–64 chars
- `fps`: `24`, `30`, or `60` (default `30`)
- `shots`: `1` to `24` shots
- Shot `duration`: `0.5` to `60.0` seconds
- Total video duration: up to `120.0` seconds
- `camera.speed` & `camera.distance`: `0.1` to `3.0`
- Color `params`: strict `#rrggbb` (7 chars)
- Number `params`: value must stay within `[min, max]` if provided
