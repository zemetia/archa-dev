import * as THREE from 'three';
import { HOME_POSITION, HOME_TARGET, type CameraPose, type ParamMap } from '../types';
import type { HostMessage, SandboxMessage, SandboxStage } from './protocol';
import type { PostSettings, SceneContext, SceneModule } from './sceneContext';
import {
  buildAssetTextures,
  createDefaultPostSettings,
  createSceneContext,
  disposeAssetTextures,
} from './runtime/context';
import { hashCanvasPixels, installSandboxGuards } from './runtime/determinism';
import { vfovFor } from './runtime/math';
import { createPostPipeline, type PostPipeline } from './runtime/post';
import { createRenderer, disposeSceneResources, resizeRenderer } from './runtime/renderer';
import { compileScene, runRenderAt, runSetup } from './runtime/scene-loader';

const parentWindow = window.parent;
const sendToParent = parentWindow.postMessage.bind(parentWindow);
const listen = window.addEventListener.bind(window);
const canvas = document.getElementById('stage') as HTMLCanvasElement;

let renderer: THREE.WebGLRenderer | null = null;
let scene: THREE.Scene | null = null;
let camera: THREE.PerspectiveCamera | null = null;
let postPipeline: PostPipeline | null = null;
let postSettings: PostSettings = createDefaultPostSettings();
let assetTextures: Record<string, THREE.Texture> = {};
let ctx: SceneContext | null = null;
let activeModule: SceneModule | null = null;
let currentWidth = 1;
let currentHeight = 1;
let currentDuration = 1;
let lastPose: CameraPose = {
  position: HOME_POSITION,
  target: HOME_TARGET,
  roll: 0,
  fovScale: 1,
  focus: 0.5,
  aperture: 0,
};
let lastParams: ParamMap = {};

function reply(message: SandboxMessage, transfer?: Transferable[]): void {
  if (transfer && transfer.length > 0) {
    sendToParent(message, '*', transfer);
  } else {
    sendToParent(message, '*');
  }
}

function replyError(stage: SandboxStage, err: unknown, id?: number): void {
  const message = err instanceof Error ? err.message : String(err);
  reply({ type: 'error', id, stage, message });
}

function applyPose(cam: THREE.PerspectiveCamera, pose: CameraPose, aspect: number): void {
  cam.position.set(pose.position[0], pose.position[1], pose.position[2]);
  cam.up.set(0, 1, 0);
  cam.lookAt(pose.target[0], pose.target[1], pose.target[2]);
  if (pose.roll !== 0) {
    cam.rotateZ(pose.roll);
  }
  cam.aspect = aspect;
  cam.fov = vfovFor(aspect) * pose.fovScale;
  cam.updateProjectionMatrix();
}

function clearShot(): void {
  if (scene) disposeSceneResources(scene);
  disposeAssetTextures(assetTextures);
  assetTextures = {};
  activeModule = null;
  ctx = null;
  postSettings = createDefaultPostSettings();
}

function handleInit(width: number, height: number, pixelRatio: number): void {
  try {
    currentWidth = Math.max(1, width);
    currentHeight = Math.max(1, height);
    const aspect = currentWidth / currentHeight;

    renderer = createRenderer(canvas, currentWidth, currentHeight, pixelRatio);
    scene = new THREE.Scene();
    camera = new THREE.PerspectiveCamera(vfovFor(aspect), aspect, 0.05, 500);
    applyPose(camera, lastPose, aspect);
    postPipeline = createPostPipeline(renderer, scene, camera, currentWidth, currentHeight);

    reply({ type: 'ready' });
  } catch (err) {
    replyError('init', err);
  }
}

function handleResize(width: number, height: number): void {
  currentWidth = Math.max(1, width);
  currentHeight = Math.max(1, height);
  if (!renderer || !camera || !postPipeline) return;

  resizeRenderer(renderer, currentWidth, currentHeight);
  postPipeline.resize(currentWidth, currentHeight);
  const aspect = currentWidth / currentHeight;
  camera.aspect = aspect;
  camera.fov = vfovFor(aspect) * lastPose.fovScale;
  camera.updateProjectionMatrix();

  if (ctx) {
    ctx.width = currentWidth;
    ctx.height = currentHeight;
    ctx.aspect = aspect;
  }
}

function handleLoad(msg: Extract<HostMessage, { type: 'load' }>): void {
  if (!renderer || !scene || !camera) {
    replyError('load', 'runtime not initialized');
    return;
  }

  installSandboxGuards();
  clearShot();

  const compiled = compileScene(msg.code);
  if (!compiled.ok) {
    reply({ type: 'error', stage: 'load', message: compiled.message });
    return;
  }

  currentDuration = Math.max(0.001, msg.duration);
  lastParams = { ...msg.params };
  assetTextures = buildAssetTextures(msg.assets);
  ctx = createSceneContext({
    scene,
    camera,
    renderer,
    width: currentWidth,
    height: currentHeight,
    params: lastParams,
    duration: currentDuration,
    seed: msg.seed,
    assets: assetTextures,
    post: postSettings,
  });

  const setupResult = runSetup(compiled.module, ctx);
  if (!setupResult.ok) {
    clearShot();
    reply({ type: 'error', stage: 'setup', message: setupResult.message });
    return;
  }

  activeModule = compiled.module;
  reply({ type: 'loaded', shotId: msg.shotId });
}

function renderFrame(t: number, pose: CameraPose, params: ParamMap): string | null {
  if (!renderer || !camera || !postPipeline || !activeModule || !ctx) {
    return 'no shot loaded';
  }
  const aspect = currentWidth / currentHeight;
  applyPose(camera, pose, aspect);
  ctx.params = params;
  ctx.width = currentWidth;
  ctx.height = currentHeight;
  ctx.aspect = aspect;

  const result = runRenderAt(activeModule, t, ctx);
  if (!result.ok) return result.message;

  postPipeline.render(postSettings, pose);
  return null;
}

function handleProbe(id: number): void {
  if (!renderer || !activeModule || !ctx) {
    reply({ type: 'probed', id, deterministic: false });
    return;
  }

  const probeT = currentDuration / 3;
  const err1 = renderFrame(probeT, lastPose, lastParams);
  if (err1) {
    reply({ type: 'error', id, stage: 'render', message: err1 });
    return;
  }
  const gl = renderer.getContext();
  const h1 = hashCanvasPixels(gl, gl.drawingBufferWidth, gl.drawingBufferHeight);

  const err2 = renderFrame(probeT, lastPose, lastParams);
  if (err2) {
    reply({ type: 'error', id, stage: 'render', message: err2 });
    return;
  }
  const h2 = hashCanvasPixels(gl, gl.drawingBufferWidth, gl.drawingBufferHeight);

  reply({ type: 'probed', id, deterministic: h1 === h2 });
}

function handleRender(msg: Extract<HostMessage, { type: 'render' }>): void {
  lastPose = msg.pose;
  lastParams = msg.params;

  const err = renderFrame(msg.t, msg.pose, msg.params);
  if (err) {
    reply({ type: 'error', id: msg.id, stage: 'render', message: err });
    return;
  }

  if (!msg.snapshot) {
    reply({ type: 'rendered', id: msg.id });
    return;
  }

  // Synchronous on purpose: `toBlob` encodes in idle time, which a page that is not animating (an export
  // running in the background) hardly ever gets, so frames arrived about one every few seconds.
  try {
    const buffer = dataUrlToBuffer(canvas.toDataURL(msg.snapshot.mime, msg.snapshot.quality));
    reply({ type: 'rendered', id: msg.id, buffer }, [buffer]);
  } catch (snapshotErr) {
    replyError('render', snapshotErr, msg.id);
  }
}

function dataUrlToBuffer(url: string): ArrayBuffer {
  const comma = url.indexOf(',');
  if (comma < 0) throw new Error('failed to encode snapshot');
  const binary = atob(url.slice(comma + 1));
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i += 1) bytes[i] = binary.charCodeAt(i);
  return bytes.buffer;
}

function handleDispose(): void {
  clearShot();
  postPipeline?.dispose();
  postPipeline = null;
  renderer?.dispose();
  renderer = null;
  scene = null;
  camera = null;
}

listen('message', (event: MessageEvent<unknown>) => {
  if (event.source !== parentWindow) return;
  const msg = event.data as HostMessage | null;
  if (!msg || typeof msg !== 'object' || typeof msg.type !== 'string') return;

  switch (msg.type) {
    case 'init':
      handleInit(msg.width, msg.height, msg.pixelRatio);
      break;
    case 'resize':
      handleResize(msg.width, msg.height);
      break;
    case 'load':
      handleLoad(msg);
      break;
    case 'probe':
      handleProbe(msg.id);
      break;
    case 'render':
      handleRender(msg);
      break;
    case 'dispose':
      handleDispose();
      break;
  }
});
