let world = null;
let bgLayer = null;
let midLayer = null;
let fgLayer = null;
let dust = null;
let dustMat = null;

function setup(ctx) {
  const { THREE, lib, scene } = ctx;

  lib.background('#0c1220', '#182235');
  lib.lightRig({
    key: '#fff6e9',
    fill: '#8ba4d0',
    rim: '#d4e2ff',
    intensity: 1.2,
  });

  ctx.post.bloom.enabled = true;
  ctx.post.bloom.strength = 0.2;
  ctx.post.bloom.radius = 0.45;
  ctx.post.bloom.threshold = 0.85;
  ctx.post.dof.enabled = true;
  ctx.post.dof.maxBlur = 0.008;

  world = new THREE.Group();
  scene.add(world);

  // Expects three cut-out picture assets registered in `assets`: bg, mid, fg
  // Overscan deeper layers slightly so slow sideways drift never reveals empty edges.
  bgLayer = lib.layer('bg', -3.6, { scale: 1.38, x: 0, y: 0 });
  midLayer = lib.layer('mid', -1.2, { scale: 1.14, x: 0, y: 0 });
  fgLayer = lib.layer('fg', 0.9, { scale: 1.06, x: 0, y: -0.05 });

  world.add(bgLayer);
  world.add(midLayer);
  world.add(fgLayer);

  // Soft dust motes between mid and foreground to tie the cut-out layers together
  dust = lib.particles({
    count: 48,
    size: 0.04,
    color: '#ffe6bd',
    spread: [3.2, 1.8, 2.0],
    at: (i, t, rand) => {
      const xBase = (rand(i * 4 + 1) - 0.5) * 6.0;
      const yBase = (rand(i * 4 + 2) - 0.5) * 3.2;
      const zBase = -1.5 + rand(i * 4 + 3) * 2.8;
      const drift = lib.noise(i * 0.7, t * 0.25);
      return [
        xBase + Math.sin(t * 0.35 + i) * 0.15,
        yBase + Math.cos(t * 0.28 + i * 1.3) * 0.12 + drift * 0.1,
        zBase,
      ];
    },
  });
  dustMat = dust.object.material;
  world.add(dust.object);
}

function renderAt(t, ctx) {
  const depthSpread = Number(ctx.params.depthSpread ?? 1.0);
  const dustColor = String(ctx.params.dustColor || '#ffe6bd');
  const driftBoost = Number(ctx.params.driftBoost ?? 1.0);

  // Keep framing balanced if the person previews in a taller ratio
  const fitScale = Math.min(1, ctx.aspect / (16 / 9));
  world.scale.setScalar(ctx.aspect < 1 ? fitScale * 1.35 : 1.0);

  // Adjust parallax z-spacing from the live slider
  bgLayer.position.z = -3.6 * depthSpread;
  midLayer.position.z = -1.2 * depthSpread;
  fgLayer.position.z = 0.9 * depthSpread;

  // Subtle counter-drift across depth layers enhances the 2.5D feel
  const phase = t * 0.25 * driftBoost;
  bgLayer.position.x = Math.sin(phase) * -0.05;
  midLayer.position.x = Math.sin(phase) * 0.04;
  fgLayer.position.x = Math.sin(phase) * 0.12;

  if (dustMat && dustMat.color) {
    dustMat.color.set(dustColor);
  }
  dust.update(t);
}
