import * as THREE from 'three';
import { BokehPass } from 'three/examples/jsm/postprocessing/BokehPass.js';
import { EffectComposer } from 'three/examples/jsm/postprocessing/EffectComposer.js';
import { OutputPass } from 'three/examples/jsm/postprocessing/OutputPass.js';
import { RenderPass } from 'three/examples/jsm/postprocessing/RenderPass.js';
import { UnrealBloomPass } from 'three/examples/jsm/postprocessing/UnrealBloomPass.js';
import type { CameraPose } from '../../types';
import type { PostSettings } from '../sceneContext';
import { lerp } from './math';

export interface PostPipeline {
  render(post: PostSettings, pose: CameraPose): void;
  resize(width: number, height: number): void;
  dispose(): void;
}

export function createPostPipeline(
  renderer: THREE.WebGLRenderer,
  scene: THREE.Scene,
  camera: THREE.PerspectiveCamera,
  width: number,
  height: number,
): PostPipeline {
  const composer = new EffectComposer(renderer);
  const renderPass = new RenderPass(scene, camera);
  const bloomPass = new UnrealBloomPass(new THREE.Vector2(width, height), 0.4, 0.4, 0.85);
  const bokehPass = new BokehPass(scene, camera, {
    focus: 6,
    aspect: width / Math.max(1, height),
    aperture: 0,
    maxblur: 0.01,
  });
  const outputPass = new OutputPass();

  bloomPass.enabled = false;
  bokehPass.enabled = false;

  composer.addPass(renderPass);
  composer.addPass(bloomPass);
  composer.addPass(bokehPass);
  composer.addPass(outputPass);

  const render = (post: PostSettings, pose: CameraPose): void => {
    const useBloom = post.bloom.enabled;
    const useDof = post.dof.enabled && pose.aperture > 0;

    if (!useBloom && !useDof) {
      renderer.render(scene, camera);
      return;
    }

    bloomPass.enabled = useBloom;
    if (useBloom) {
      bloomPass.strength = post.bloom.strength;
      bloomPass.radius = post.bloom.radius;
      bloomPass.threshold = post.bloom.threshold;
    }

    bokehPass.enabled = useDof;
    if (useDof) {
      const uniforms = bokehPass.materialBokeh.uniforms;
      if (uniforms.focus) uniforms.focus.value = lerp(1.5, 16, pose.focus);
      if (uniforms.aperture) uniforms.aperture.value = pose.aperture * 0.002;
      if (uniforms.maxblur) uniforms.maxblur.value = post.dof.maxBlur;
    }

    composer.render();
  };

  const resize = (nextWidth: number, nextHeight: number): void => {
    const w = Math.max(1, nextWidth);
    const h = Math.max(1, nextHeight);
    composer.setSize(w, h);
    bloomPass.resolution.set(w, h);
    const uniforms = bokehPass.materialBokeh.uniforms;
    if (uniforms.aspect) uniforms.aspect.value = w / h;
  };

  const dispose = (): void => {
    bloomPass.dispose();
    composer.dispose();
  };

  return { render, resize, dispose };
}
