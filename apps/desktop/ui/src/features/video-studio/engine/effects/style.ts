export interface RevealWindow {
  readonly x0: number;
  readonly x1: number;
}

export interface LayerStyle {
  readonly opacity: number;
  readonly offsetX: number;
  readonly offsetY: number;
  readonly scale: number;
  readonly rotation: number;
  readonly blur: number;
  readonly brightness: number;
  readonly contrast: number;
  readonly saturation: number;
  readonly textReveal: number;
  readonly reveal: RevealWindow | null;
}

export const IDENTITY_STYLE: LayerStyle = Object.freeze({
  opacity: 1,
  offsetX: 0,
  offsetY: 0,
  scale: 1,
  rotation: 0,
  blur: 0,
  brightness: 1,
  contrast: 1,
  saturation: 1,
  textReveal: 1,
  reveal: null,
});

export function isIdentityStyle(style: LayerStyle): boolean {
  return (
    style.opacity === 1 &&
    style.offsetX === 0 &&
    style.offsetY === 0 &&
    style.scale === 1 &&
    style.rotation === 0 &&
    style.blur === 0 &&
    style.brightness === 1 &&
    style.contrast === 1 &&
    style.saturation === 1 &&
    style.textReveal === 1 &&
    style.reveal === null
  );
}

function intersectReveal(a: RevealWindow | null, b: RevealWindow | null): RevealWindow | null {
  if (a === null) return b ? { x0: b.x0, x1: b.x1 } : null;
  if (b === null) return { x0: a.x0, x1: a.x1 };
  return {
    x0: Math.max(a.x0, b.x0),
    x1: Math.min(a.x1, b.x1),
  };
}

export function combineStyles(a: LayerStyle, b: LayerStyle): LayerStyle {
  return {
    opacity: a.opacity * b.opacity,
    offsetX: a.offsetX + b.offsetX,
    offsetY: a.offsetY + b.offsetY,
    scale: a.scale * b.scale,
    rotation: a.rotation + b.rotation,
    blur: Math.max(a.blur, b.blur),
    brightness: a.brightness * b.brightness,
    contrast: a.contrast * b.contrast,
    saturation: a.saturation * b.saturation,
    textReveal: Math.min(a.textReveal, b.textReveal),
    reveal: intersectReveal(a.reveal, b.reveal),
  };
}
