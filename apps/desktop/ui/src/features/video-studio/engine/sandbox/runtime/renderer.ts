import * as THREE from 'three';

export function createRenderer(
  canvas: HTMLCanvasElement,
  width: number,
  height: number,
  pixelRatio: number,
): THREE.WebGLRenderer {
  const renderer = new THREE.WebGLRenderer({
    canvas,
    antialias: true,
    preserveDrawingBuffer: true,
    powerPreference: 'high-performance',
  });
  renderer.outputColorSpace = THREE.SRGBColorSpace;
  renderer.toneMapping = THREE.ACESFilmicToneMapping;
  renderer.toneMappingExposure = 1;
  renderer.setPixelRatio(Math.max(1, pixelRatio));
  renderer.setSize(Math.max(1, width), Math.max(1, height), false);
  return renderer;
}

export function resizeRenderer(renderer: THREE.WebGLRenderer, width: number, height: number): void {
  renderer.setSize(Math.max(1, width), Math.max(1, height), false);
}

function disposeMaterial(material: THREE.Material): void {
  material.dispose();
  for (const value of Object.values(material)) {
    if (value instanceof THREE.Texture) {
      value.dispose();
    }
  }
}

export function disposeSceneResources(scene: THREE.Scene): void {
  const bg = scene.background;
  if (bg instanceof THREE.Texture) {
    bg.dispose();
    scene.background = null;
  }

  scene.traverse((obj) => {
    if (obj instanceof THREE.Mesh || obj instanceof THREE.Points || obj instanceof THREE.Line) {
      obj.geometry.dispose();
      const mat = obj.material;
      if (Array.isArray(mat)) {
        for (const item of mat) disposeMaterial(item);
      } else if (mat) {
        disposeMaterial(mat);
      }
    }
  });
  scene.clear();
}
