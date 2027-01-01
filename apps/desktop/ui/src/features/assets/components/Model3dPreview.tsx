import { Box } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import * as THREE from 'three';
import { OrbitControls } from 'three/examples/jsm/controls/OrbitControls.js';
import { GLTFLoader } from 'three/examples/jsm/loaders/GLTFLoader.js';
import { readAsset } from '../api/assetsApi';
import { isGltfPath } from './assetIcons';

export interface Model3dPreviewProps {
  path: string;
}

function disposeObject(root: THREE.Object3D): void {
  root.traverse((obj) => {
    if (!(obj instanceof THREE.Mesh)) return;
    obj.geometry.dispose();
    const materials = Array.isArray(obj.material) ? obj.material : [obj.material];
    for (const mat of materials) {
      for (const value of Object.values(mat)) {
        if (value instanceof THREE.Texture) {
          value.dispose();
        }
      }
      mat.dispose();
    }
  });
}

export default function Model3dPreview({ path }: Model3dPreviewProps) {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const [error, setError] = useState<string | null>(null);
  const supported = isGltfPath(path);

  useEffect(() => {
    if (!supported) {
      setError(null);
      return;
    }
    const container = containerRef.current;
    if (!container) return;

    let disposed = false;
    let visible = true;
    let rafId = 0;
    let loadedRoot: THREE.Object3D | null = null;
    setError(null);

    const width = Math.max(container.clientWidth, 1);
    const height = Math.max(container.clientHeight, 200);

    const scene = new THREE.Scene();
    const camera = new THREE.PerspectiveCamera(45, width / height, 0.01, 1000);
    const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true });
    renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
    renderer.setSize(width, height);
    container.appendChild(renderer.domElement);

    const hemi = new THREE.HemisphereLight(0xffffff, 0x334155, 1.4);
    scene.add(hemi);
    const dir = new THREE.DirectionalLight(0xffffff, 1.2);
    dir.position.set(4, 6, 5);
    scene.add(dir);

    const controls = new OrbitControls(camera, renderer.domElement);
    controls.enableDamping = true;
    controls.dampingFactor = 0.08;

    const animate = () => {
      if (disposed || !visible) {
        rafId = 0;
        return;
      }
      controls.update();
      renderer.render(scene, camera);
      rafId = window.requestAnimationFrame(animate);
    };

    const startLoop = () => {
      if (!disposed && visible && rafId === 0) {
        rafId = window.requestAnimationFrame(animate);
      }
    };

    const observer =
      typeof IntersectionObserver === 'undefined'
        ? null
        : new IntersectionObserver((entries) => {
            visible = entries.some((item) => item.isIntersecting);
            if (visible) startLoop();
          });
    observer?.observe(container);

    const resizeObserver =
      typeof ResizeObserver === 'undefined'
        ? null
        : new ResizeObserver((entries) => {
            const rect = entries[0]?.contentRect;
            if (!rect || rect.width <= 0 || rect.height <= 0) return;
            camera.aspect = rect.width / rect.height;
            camera.updateProjectionMatrix();
            renderer.setSize(rect.width, rect.height);
          });
    resizeObserver?.observe(container);

    readAsset(path)
      .then((buffer) => {
        if (disposed) return;
        const loader = new GLTFLoader();
        loader.parse(
          buffer,
          '',
          (gltf) => {
            if (disposed) {
              disposeObject(gltf.scene);
              return;
            }
            loadedRoot = gltf.scene;
            scene.add(gltf.scene);

            const box = new THREE.Box3().setFromObject(gltf.scene);
            const center = box.getCenter(new THREE.Vector3());
            const size = box.getSize(new THREE.Vector3());
            const maxDim = Math.max(size.x, size.y, size.z, 0.001);
            const distance = maxDim * 1.8;

            camera.near = Math.max(maxDim / 1000, 0.001);
            camera.far = Math.max(maxDim * 100, 100);
            camera.position.set(
              center.x + distance,
              center.y + distance * 0.7,
              center.z + distance,
            );
            camera.updateProjectionMatrix();
            controls.target.copy(center);
            controls.update();
            startLoop();
          },
          () => {
            if (!disposed) setError('Cannot preview this 3D file');
          },
        );
      })
      .catch(() => {
        if (!disposed) setError('Cannot preview this 3D file');
      });

    return () => {
      disposed = true;
      if (rafId !== 0) window.cancelAnimationFrame(rafId);
      observer?.disconnect();
      resizeObserver?.disconnect();
      controls.dispose();
      if (loadedRoot) {
        scene.remove(loadedRoot);
        disposeObject(loadedRoot);
      }
      renderer.dispose();
      renderer.domElement.remove();
    };
  }, [path, supported]);

  if (!supported) {
    return (
      <div className="flex h-[200px] flex-col items-center justify-center gap-2 rounded-lg bg-panel-2 p-3 text-center text-[11px] text-fg-muted">
        <Box className="h-6 w-6" aria-hidden="true" />
        <span>Preview supports .glb and .gltf</span>
      </div>
    );
  }

  if (error) {
    return (
      <div className="flex h-[200px] flex-col items-center justify-center gap-2 rounded-lg bg-panel-2 p-3 text-center text-[11px] text-fg-muted">
        <Box className="h-6 w-6" aria-hidden="true" />
        <span>{error}</span>
      </div>
    );
  }

  return (
    <div ref={containerRef} className="h-[200px] w-full overflow-hidden rounded-lg bg-panel-2" />
  );
}
