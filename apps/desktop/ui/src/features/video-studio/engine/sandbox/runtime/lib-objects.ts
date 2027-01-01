import * as THREE from 'three';
import type { ParticleOptions, Text3dOptions } from '../sceneContext';
import { layerFrameSize, vfovFor } from './math';

/**
 * Creates a crisp 3D-extruded text object using a high-resolution `CanvasTexture`.
 * Note: `three@0.188.0` no longer bundles `examples/fonts/*.typeface.json`, so this
 * avoids external font downloads while still providing depth thickness and lighting response.
 */
export function createText3d(text: string, options: Text3dOptions = {}): THREE.Object3D {
  const size = options.size ?? 1;
  const depth = Math.max(0, options.depth ?? 0.12);
  const color = options.color ?? '#ffffff';
  const metalness = options.metalness ?? 0.15;
  const roughness = options.roughness ?? 0.45;
  const fontSizePx = 192;
  const font = `${options.bevel === false ? '600' : '800'} ${fontSizePx}px system-ui, sans-serif`;

  const measureCanvas = document.createElement('canvas');
  const measureCtx = measureCanvas.getContext('2d');
  if (!measureCtx) {
    return new THREE.Group();
  }
  measureCtx.font = font;
  const metrics = measureCtx.measureText(text || ' ');
  const pad = Math.ceil(fontSizePx * 0.25);
  const widthPx = Math.max(4, Math.ceil(metrics.width + pad * 2));
  const heightPx = Math.max(4, Math.ceil(fontSizePx * 1.4 + pad * 2));

  const canvas = document.createElement('canvas');
  canvas.width = widthPx;
  canvas.height = heightPx;
  const ctx = canvas.getContext('2d');
  if (ctx) {
    ctx.clearRect(0, 0, widthPx, heightPx);
    ctx.font = font;
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    ctx.fillStyle = color;
    ctx.fillText(text, widthPx / 2, heightPx / 2);
  }

  const texture = new THREE.CanvasTexture(canvas);
  texture.colorSpace = THREE.SRGBColorSpace;
  texture.anisotropy = 4;
  texture.needsUpdate = true;

  const worldHeight = size * 1.4;
  const worldWidth = worldHeight * (widthPx / heightPx);
  const geometry = new THREE.PlaneGeometry(worldWidth, worldHeight);

  const frontMaterial = new THREE.MeshStandardMaterial({
    map: texture,
    transparent: true,
    alphaTest: 0.08,
    metalness,
    roughness,
    side: THREE.DoubleSide,
  });

  const group = new THREE.Group();
  const slices = depth > 0 ? Math.min(8, Math.max(2, Math.round(depth * 24))) : 1;

  if (slices === 1) {
    group.add(new THREE.Mesh(geometry, frontMaterial));
    return group;
  }

  const sideColor = new THREE.Color(color).multiplyScalar(0.55);
  const sideMaterial = new THREE.MeshStandardMaterial({
    map: texture,
    color: sideColor,
    transparent: true,
    alphaTest: 0.08,
    metalness,
    roughness: Math.min(1, roughness + 0.15),
    side: THREE.DoubleSide,
  });

  for (let i = 0; i < slices; i += 1) {
    const zOffset = -depth / 2 + (depth * i) / (slices - 1);
    const mesh = new THREE.Mesh(geometry, i === slices - 1 ? frontMaterial : sideMaterial);
    mesh.position.z = zOffset;
    group.add(mesh);
  }
  return group;
}

export function createParticles(
  options: ParticleOptions,
  rand: (n: number) => number,
): { object: THREE.Points; update: (t: number) => void } {
  const count = Math.max(0, Math.floor(options.count));
  const positions = new Float32Array(count * 3);
  const geometry = new THREE.BufferGeometry();
  const attr = new THREE.BufferAttribute(positions, 3);
  geometry.setAttribute('position', attr);

  const material = new THREE.PointsMaterial({
    color: options.color ?? '#ffffff',
    size: options.size ?? 0.05,
    sizeAttenuation: true,
    transparent: true,
    opacity: 0.9,
  });

  const object = new THREE.Points(geometry, material);

  const update = (t: number): void => {
    for (let i = 0; i < count; i += 1) {
      const [x, y, z] = options.at(i, t, rand);
      const idx = i * 3;
      positions[idx] = x;
      positions[idx + 1] = y;
      positions[idx + 2] = z;
    }
    attr.needsUpdate = true;
  };

  update(0);
  return { object, update };
}

/** Crops the picture to fill a plane of `planeAspect` without stretching it (CSS `object-fit: cover`). */
function coverCrop(texture: THREE.Texture, planeAspect: number): void {
  const image = texture.image as { width?: number; height?: number } | undefined;
  if (!image?.width || !image.height) return;
  const imageAspect = image.width / image.height;
  texture.repeat.set(1, 1);
  texture.offset.set(0, 0);
  if (imageAspect > planeAspect) {
    texture.repeat.x = planeAspect / imageAspect;
    texture.offset.x = (1 - texture.repeat.x) / 2;
  } else {
    texture.repeat.y = imageAspect / planeAspect;
    texture.offset.y = (1 - texture.repeat.y) / 2;
  }
}

export function createLayer(
  asset: string,
  z: number,
  assets: Record<string, THREE.Texture>,
  aspect: number,
  options: { scale?: number; x?: number; y?: number } = {},
): THREE.Mesh {
  const texture = assets[asset];
  const { width, height } = layerFrameSize(vfovFor(aspect), aspect, z);
  const scale = options.scale ?? 1;
  const geometry = new THREE.PlaneGeometry(width * scale, height * scale);
  const material = new THREE.MeshBasicMaterial({
    map: texture ?? null,
    color: texture ? '#ffffff' : '#222222',
    transparent: true,
    side: THREE.DoubleSide,
  });
  if (texture) coverCrop(texture, (width * scale) / (height * scale));
  const mesh = new THREE.Mesh(geometry, material);
  mesh.position.set(options.x ?? 0, options.y ?? 0, z);
  return mesh;
}

export function applyBackground(scene: THREE.Scene, top: string, bottom: string): void {
  const canvas = document.createElement('canvas');
  canvas.width = 2;
  canvas.height = 256;
  const ctx = canvas.getContext('2d');
  if (ctx) {
    const grad = ctx.createLinearGradient(0, 0, 0, 256);
    grad.addColorStop(0, top);
    grad.addColorStop(1, bottom);
    ctx.fillStyle = grad;
    ctx.fillRect(0, 0, 2, 256);
  }
  const texture = new THREE.CanvasTexture(canvas);
  texture.colorSpace = THREE.SRGBColorSpace;
  texture.needsUpdate = true;

  if (scene.background instanceof THREE.Texture) {
    scene.background.dispose();
  }
  scene.background = texture;
}

export function createLightRig(
  options: { key?: string; fill?: string; rim?: string; intensity?: number } = {},
): THREE.Group {
  const group = new THREE.Group();
  const base = options.intensity ?? 1;

  const ambient = new THREE.AmbientLight('#ffffff', 0.35 * base);
  group.add(ambient);

  const keyLight = new THREE.DirectionalLight(options.key ?? '#fff6e8', 2.2 * base);
  keyLight.position.set(4, 5, 6);
  group.add(keyLight);

  const fillLight = new THREE.DirectionalLight(options.fill ?? '#b8d4ff', 0.9 * base);
  fillLight.position.set(-5, 1, 4);
  group.add(fillLight);

  const rimLight = new THREE.DirectionalLight(options.rim ?? '#ffffff', 1.4 * base);
  rimLight.position.set(0, 3, -6);
  group.add(rimLight);

  return group;
}
