let stage = null;
let bottleGroup = null;
let labelMat = null;
let collarMat = null;
let capMat = null;
let liquidMat = null;
let ringMat = null;
let sparkles = null;
let sparkleMat = null;

function setup(ctx) {
  const { THREE, scene, lib } = ctx;

  lib.background('#12101a', '#241b2a');
  lib.lightRig({
    key: '#fff4e4',
    fill: '#6c7ca8',
    rim: '#e2b87b',
    intensity: 1.5,
  });

  ctx.post.bloom.enabled = true;
  ctx.post.bloom.strength = 0.38;
  ctx.post.bloom.radius = 0.4;
  ctx.post.bloom.threshold = 0.78;
  ctx.post.dof.enabled = false;

  stage = new THREE.Group();
  scene.add(stage);

  // Pedestal base
  const pedestalGeo = new THREE.CylinderGeometry(1.15, 1.32, 0.28, 48);
  const pedestalMat = new THREE.MeshStandardMaterial({
    color: '#1b1822',
    metalness: 0.45,
    roughness: 0.32,
  });
  const pedestal = new THREE.Mesh(pedestalGeo, pedestalMat);
  pedestal.position.y = -1.04;
  stage.add(pedestal);

  // Accent rim ring on the pedestal top
  const ringGeo = new THREE.TorusGeometry(1.14, 0.018, 16, 72);
  ringMat = new THREE.MeshStandardMaterial({
    color: '#e2b87b',
    emissive: '#e2b87b',
    emissiveIntensity: 0.55,
    metalness: 0.9,
    roughness: 0.2,
  });
  const ring = new THREE.Mesh(ringGeo, ringMat);
  ring.rotation.x = Math.PI / 2;
  ring.position.y = -0.9;
  stage.add(ring);

  // Bottle assembly (~2 units tall sitting on the pedestal)
  bottleGroup = new THREE.Group();
  bottleGroup.position.y = 0.02;
  stage.add(bottleGroup);

  // Inner perfume liquid
  const liquidGeo = new THREE.CylinderGeometry(0.46, 0.48, 1.02, 40);
  liquidMat = new THREE.MeshStandardMaterial({
    color: '#e2b87b',
    emissive: '#e2b87b',
    emissiveIntensity: 0.22,
    metalness: 0.15,
    roughness: 0.22,
    transparent: true,
    opacity: 0.85,
  });
  const liquid = new THREE.Mesh(liquidGeo, liquidMat);
  liquid.position.y = -0.34;
  bottleGroup.add(liquid);

  // Glass outer cylinder body
  const bodyGeo = new THREE.CylinderGeometry(0.54, 0.56, 1.32, 48);
  const glassMat = new THREE.MeshPhysicalMaterial({
    color: '#f7f3ff',
    metalness: 0.05,
    roughness: 0.08,
    transmission: 0.65,
    thickness: 0.45,
    transparent: true,
    opacity: 0.92,
  });
  const body = new THREE.Mesh(bodyGeo, glassMat);
  body.position.y = -0.24;
  bottleGroup.add(body);

  // Front label plane slightly in front of the glass body
  const labelGeo = new THREE.PlaneGeometry(0.62, 0.62);
  labelMat = new THREE.MeshStandardMaterial({
    color: '#f6f1e7',
    emissive: '#e2b87b',
    emissiveIntensity: 0.08,
    metalness: 0.1,
    roughness: 0.65,
  });
  const label = new THREE.Mesh(labelGeo, labelMat);
  label.position.set(0, -0.22, 0.57);
  bottleGroup.add(label);

  // Metallic neck collar
  const collarGeo = new THREE.CylinderGeometry(0.18, 0.22, 0.18, 32);
  collarMat = new THREE.MeshStandardMaterial({
    color: '#e2b87b',
    metalness: 0.95,
    roughness: 0.18,
  });
  const collar = new THREE.Mesh(collarGeo, collarMat);
  collar.position.y = 0.5;
  bottleGroup.add(collar);

  // Sculpted cap
  const capGeo = new THREE.CylinderGeometry(0.28, 0.28, 0.42, 32);
  capMat = new THREE.MeshStandardMaterial({
    color: '#221d2b',
    metalness: 0.65,
    roughness: 0.24,
  });
  const cap = new THREE.Mesh(capGeo, capMat);
  cap.position.y = 0.8;
  bottleGroup.add(cap);

  // Deterministic sparkle particles drifting upward around the bottle
  sparkles = lib.particles({
    count: 64,
    size: 0.045,
    color: '#e2b87b',
    spread: [1.6, 1.8, 1.6],
    at: (i, t, rand) => {
      const baseAngle = rand(i * 3 + 1) * Math.PI * 2;
      const radius = 0.78 + rand(i * 3 + 2) * 0.95;
      const speed = 0.18 + rand(i * 3 + 3) * 0.32;
      const yOffset = rand(i * 7 + 5) * 3.0;
      const y = ((yOffset + t * speed) % 3.0) - 1.3;
      const angle = baseAngle + t * (0.2 + rand(i * 5 + 2) * 0.25);
      return [
        Math.cos(angle) * radius,
        y + Math.sin(t * 1.4 + i) * 0.06,
        Math.sin(angle) * radius,
      ];
    },
  });
  sparkleMat = sparkles.object.material;
  stage.add(sparkles.object);
}

function renderAt(t, ctx) {
  const accent = String(ctx.params.accent || '#e2b87b');
  const spinSpeed = Number(ctx.params.spinSpeed ?? 0.45);
  const glow = Number(ctx.params.glow ?? 0.42);

  // Adapt framing so both 9:16 and 16:9 keep the bottle comfortably inside safe margins
  const fitScale = Math.min(1, ctx.aspect / (16 / 9));
  const portraitBoost = ctx.aspect < 1 ? 1.45 : 1.0;
  stage.scale.setScalar(fitScale * portraitBoost);

  // Pure time-driven rotation and subtle float
  const u = ctx.lib.clamp(t / Math.max(ctx.duration, 0.001), 0, 1);
  bottleGroup.rotation.y = -0.35 + t * spinSpeed;
  bottleGroup.position.y = 0.02 + Math.sin(t * 1.3) * 0.04;

  // Apply live accent colour and glow intensity
  collarMat.color.set(accent);
  ringMat.color.set(accent);
  ringMat.emissive.set(accent);
  ringMat.emissiveIntensity = 0.25 + glow * 1.1;
  liquidMat.color.set(accent);
  liquidMat.emissive.set(accent);
  liquidMat.emissiveIntensity = glow * 0.45;
  labelMat.emissive.set(accent);
  labelMat.emissiveIntensity = glow * 0.14;
  capMat.emissive.set(accent);
  capMat.emissiveIntensity = 0.04 * ctx.lib.ease.easeInOut(u);
  if (sparkleMat && sparkleMat.color) {
    sparkleMat.color.set(accent);
  }

  ctx.post.bloom.strength = ctx.lib.clamp(glow * 0.9, 0, 1.2);
  sparkles.update(t);
}
