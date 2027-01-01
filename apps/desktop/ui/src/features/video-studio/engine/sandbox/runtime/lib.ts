import type * as THREE from 'three';
import type { SceneLib } from '../sceneContext';
import {
  applyBackground,
  createLayer,
  createLightRig,
  createParticles,
  createText3d,
} from './lib-objects';
import { clamp, ease, lerp, noise } from './math';

export interface SceneLibDeps {
  scene: THREE.Scene;
  camera: THREE.PerspectiveCamera;
  assets: Record<string, THREE.Texture>;
  getAspect: () => number;
  rand: (n: number) => number;
}

export function createSceneLib(deps: SceneLibDeps): SceneLib {
  return {
    text3d: (text, options) => createText3d(text, options),
    particles: (options) => createParticles(options, deps.rand),
    layer: (asset, z, options) => createLayer(asset, z, deps.assets, deps.getAspect(), options),
    background: (top, bottom) => applyBackground(deps.scene, top, bottom),
    lightRig: (options) => {
      const rig = createLightRig(options);
      deps.scene.add(rig);
      return rig;
    },
    ease,
    clamp,
    lerp,
    noise,
  };
}
