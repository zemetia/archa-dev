import * as THREE from 'three';
import type { ParamMap } from '../../types';
import type { LoadedAsset } from '../protocol';
import type { PostSettings, SceneContext } from '../sceneContext';
import { createSceneLib } from './lib';
import { createRand } from './math';

export function createDefaultPostSettings(): PostSettings {
  return {
    bloom: { enabled: false, strength: 0.4, radius: 0.4, threshold: 0.85 },
    dof: { enabled: false, maxBlur: 0.01 },
  };
}

export function buildAssetTextures(assets: LoadedAsset[]): Record<string, THREE.Texture> {
  const textures: Record<string, THREE.Texture> = {};
  for (const asset of assets) {
    const texture = new THREE.Texture(asset.bitmap);
    texture.colorSpace = THREE.SRGBColorSpace;
    texture.needsUpdate = true;
    textures[asset.name] = texture;
  }
  return textures;
}

export function disposeAssetTextures(textures: Record<string, THREE.Texture>): void {
  for (const texture of Object.values(textures)) {
    texture.dispose();
  }
}

export interface CreateContextArgs {
  scene: THREE.Scene;
  camera: THREE.PerspectiveCamera;
  renderer: THREE.WebGLRenderer;
  width: number;
  height: number;
  params: ParamMap;
  duration: number;
  seed: number;
  assets: Record<string, THREE.Texture>;
  post: PostSettings;
}

export function createSceneContext(args: CreateContextArgs): SceneContext {
  const rand = createRand(args.seed);
  const ctx: SceneContext = {
    THREE,
    scene: args.scene,
    camera: args.camera,
    renderer: args.renderer,
    width: args.width,
    height: args.height,
    aspect: args.width / Math.max(1, args.height),
    params: { ...args.params },
    duration: args.duration,
    assets: args.assets,
    rand,
    post: args.post,
    lib: createSceneLib({
      scene: args.scene,
      camera: args.camera,
      assets: args.assets,
      getAspect: () => ctx.aspect,
      rand,
    }),
  };
  return ctx;
}
