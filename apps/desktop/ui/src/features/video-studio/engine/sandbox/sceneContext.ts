import type * as THREE from 'three';
import type { ParamMap } from '../types';

/** Post processing the scene can switch on; the sandbox applies it after `renderAt`. */
export interface PostSettings {
  bloom: { enabled: boolean; strength: number; radius: number; threshold: number };
  /** Depth of field follows the camera pose (`focus`, `aperture`); this only enables it. */
  dof: { enabled: boolean; maxBlur: number };
}

export interface Text3dOptions {
  size?: number;
  depth?: number;
  color?: string;
  bevel?: boolean;
  metalness?: number;
  roughness?: number;
}

export interface ParticleOptions {
  count: number;
  size?: number;
  color?: string;
  /** Box the particles fill, half extents. */
  spread?: [number, number, number];
  /** Called every frame: return the position of particle `i` at time `t` (pure function of i and t). */
  at: (i: number, t: number, rand: (n: number) => number) => [number, number, number];
}

export interface SceneLib {
  text3d(text: string, options?: Text3dOptions): THREE.Object3D;
  /** Points cloud whose positions are recomputed by `update(t)`. */
  particles(options: ParticleOptions): { object: THREE.Points; update: (t: number) => void };
  /** Flat picture plane for 2.5D: `z` is its depth (negative = farther); it is sized to fill the frame at z = 0. */
  layer(asset: string, z: number, options?: { scale?: number; x?: number; y?: number }): THREE.Mesh;
  /** Soft vertical gradient behind everything. */
  background(top: string, bottom: string): void;
  /** Key, fill and rim light around the origin. */
  lightRig(options?: {
    key?: string;
    fill?: string;
    rim?: string;
    intensity?: number;
  }): THREE.Group;
  ease: Record<
    'linear' | 'easeIn' | 'easeOut' | 'easeInOut' | 'cubic' | 'expo',
    (x: number) => number
  >;
  clamp(x: number, a: number, b: number): number;
  lerp(a: number, b: number, x: number): number;
  /** Smooth value noise in 1 to 3 dimensions, deterministic. */
  noise(x: number, y?: number, z?: number): number;
}

/** What scene code receives as `ctx` in `setup(ctx)` and `renderAt(t, ctx)`. */
export interface SceneContext {
  THREE: typeof THREE;
  scene: THREE.Scene;
  /** Positioned by the studio from the shot's camera preset before every `renderAt`. Do not move it. */
  camera: THREE.PerspectiveCamera;
  renderer: THREE.WebGLRenderer;
  width: number;
  height: number;
  /** width / height; layouts must adapt to it (the ratio can change at any time). */
  aspect: number;
  /** Live slider values by key (`ParamSpec.key`). Read them inside `renderAt`, never cache them in `setup`. */
  params: ParamMap;
  /** Shot length in seconds. */
  duration: number;
  /** Pictures by `AssetRef.name`, as textures. */
  assets: Record<string, THREE.Texture>;
  /** Stateless deterministic random in [0, 1): same `n`, same value, on every render. */
  rand(n: number): number;
  post: PostSettings;
  lib: SceneLib;
}

/** The shape of a scene's code: global functions, no imports, no exports. */
export interface SceneModule {
  setup?: (ctx: SceneContext) => void;
  renderAt: (t: number, ctx: SceneContext) => void;
}
