let group = null;
let line1 = null;
let line2 = null;
let barMat = null;
let accentBar = null;
let sparks = null;

function setObjectColor(root, hex, emissiveIntensity) {
  root.traverse((child) => {
    if (child.isMesh && child.material && child.material.color) {
      child.material.color.set(hex);
      if (child.material.emissive) {
        child.material.emissive.set(hex);
        child.material.emissiveIntensity = emissiveIntensity;
      }
    }
  });
}

function setup(ctx) {
  const { THREE, lib, scene } = ctx;

  lib.background('#0b0c12', '#1b1d2e');
  lib.lightRig({
    key: '#ffffff',
    fill: '#89a2ff',
    rim: '#ff6b4a',
    intensity: 1.45,
  });

  ctx.post.bloom.enabled = true;
  ctx.post.bloom.strength = 0.32;
  ctx.post.bloom.radius = 0.35;
  ctx.post.bloom.threshold = 0.8;
  ctx.post.dof.enabled = false;

  group = new THREE.Group();
  scene.add(group);

  line1 = lib.text3d('BOLD', {
    size: 0.72,
    depth: 0.16,
    color: '#f4f4f6',
    bevel: true,
    metalness: 0.25,
    roughness: 0.3,
  });
  line1.position.set(0, 0.38, 0);
  group.add(line1);

  line2 = lib.text3d('MOTION', {
    size: 0.72,
    depth: 0.18,
    color: '#ff6b4a',
    bevel: true,
    metalness: 0.35,
    roughness: 0.22,
  });
  line2.position.set(0, -0.44, 0);
  group.add(line2);

  // Clean horizontal divider rule between the two words
  const barGeo = new THREE.BoxGeometry(2.6, 0.03, 0.06);
  barMat = new THREE.MeshStandardMaterial({
    color: '#ff6b4a',
    emissive: '#ff6b4a',
    emissiveIntensity: 0.65,
    metalness: 0.6,
    roughness: 0.2,
  });
  accentBar = new THREE.Mesh(barGeo, barMat);
  accentBar.position.set(0, -0.02, 0.05);
  group.add(accentBar);

  sparks = lib.particles({
    count: 36,
    size: 0.04,
    color: '#ff6b4a',
    spread: [2.6, 1.5, 1.2],
    at: (i, t, rand) => [
      (rand(i * 3 + 1) - 0.5) * 4.2 + Math.sin(t * 0.7 + i) * 0.08,
      (rand(i * 3 + 2) - 0.5) * 2.4 + Math.cos(t * 0.6 + i) * 0.08,
      -0.8 + rand(i * 3 + 3) * 1.4,
    ],
  });
  group.add(sparks.object);
}

function renderAt(t, ctx) {
  const { ease, clamp, lerp } = ctx.lib;
  const accent = String(ctx.params.accent || '#ff6b4a');
  const textScale = Number(ctx.params.textScale ?? 1.0);
  const glow = Number(ctx.params.glow ?? 0.32);

  // Fit cleanly across 1:1, 9:16, and 16:9 ratios
  const fitScale = Math.min(1, ctx.aspect / (16 / 9));
  group.scale.setScalar(fitScale * (ctx.aspect < 1.2 ? 1.2 : 1.0) * textScale);

  // Staggered kinetic entrance driven strictly by t
  const p1 = ease.expo(clamp(t / 0.85, 0, 1));
  const p2 = ease.expo(clamp((t - 0.2) / 0.9, 0, 1));
  const pBar = ease.cubic(clamp((t - 0.12) / 0.7, 0, 1));

  line1.position.y = lerp(0.95, 0.38, p1);
  line1.rotation.x = lerp(-0.55, 0, p1);

  line2.position.y = lerp(-1.05, -0.44, p2);
  line2.rotation.x = lerp(0.55, 0, p2);

  accentBar.scale.x = Math.max(0.001, pBar);

  // Apply live accent colour and glow
  setObjectColor(line2, accent, glow * 0.45);
  barMat.color.set(accent);
  barMat.emissive.set(accent);
  barMat.emissiveIntensity = glow * 1.6;
  if (sparks.object.material && sparks.object.material.color) {
    sparks.object.material.color.set(accent);
  }
  ctx.post.bloom.strength = clamp(glow, 0, 1.0);

  sparks.update(t);
}
