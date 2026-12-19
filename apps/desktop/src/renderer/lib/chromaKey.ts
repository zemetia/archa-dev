import { chromaKey, type KeyOptions } from '@archa/core';
import { commit, toast, useStore } from './store';
import { segmentSrc } from './removeBackground';

/*
 * Colour background removal (blueprint RENDERING/07): the picture is decoded on a canvas, `chromaKey` from
 * @archa/core clears the flat backdrop (greenscreen) with soft edges and despill, and the PNG replaces the
 * layer's src in one undoable op. When the edge is not a flat colour, or keying leaves artefacts, the
 * on-device Remove background model takes over (`withFallback`).
 */

/** The pixels of any loadable src, at full size. */
async function decode(src: string): Promise<{ data: ImageData; canvas: HTMLCanvasElement }> {
  const img = new Image();
  img.src = src;
  await img.decode();
  const w = img.naturalWidth, h = img.naturalHeight;
  const canvas = document.createElement('canvas');
  canvas.width = w;
  canvas.height = h;
  const ctx = canvas.getContext('2d', { willReadFrequently: true })!;
  ctx.drawImage(img, 0, 0);
  return { data: ctx.getImageData(0, 0, w, h), canvas };
}

export type KeyOutcome = { png: string; notes: string[]; usedModel: boolean };

/**
 * Keys a picture. Without `fallback` a failed key throws with the reason; with it the on-device model
 * takes over and the notes say so.
 */
export async function keySrc(src: string, options: KeyOptions, fallback: boolean): Promise<KeyOutcome> {
  const { data, canvas } = await decode(src);
  const r = chromaKey(data.data, data.width, data.height, options);
  if (r.ok) {
    canvas.getContext('2d')!.putImageData(data, 0, 0);
    return { png: canvas.toDataURL('image/png'), notes: [`Transparent background: keyed ${r.hex} (${Math.round(r.stats.transparent * 100)}% cleared, edge ${options.feather ?? 1}px, tolerance ${options.tolerance ?? 40}). Check the screenshot for fringes; if any, right-click → Remove background.`], usedModel: false };
  }
  if (!fallback) throw new Error(r.issues[0] ?? 'Colour removal failed');
  const png = await segmentSrc(src);
  return { png, notes: [`Transparent background: colour key failed (${r.issues[0] ?? 'no flat backdrop'}) → removed with the on-device model instead.`], usedModel: true };
}

export const canKeyColor = (nodeId: string | undefined) => {
  const n = nodeId ? useStore.getState().doc?.get(nodeId) : undefined;
  return n?.type === 'image' && !useStore.getState().bgJob;
};

/** Context menu / inspector action: key out the picture's backdrop colour (sampled from its edge). */
export async function removeColorBackground(nodeId: string, options: KeyOptions = {}) {
  const st = useStore.getState();
  const node = st.doc?.get(nodeId);
  if (node?.type !== 'image' || st.bgJob) return;
  const src = node.src;
  useStore.setState({ bgJob: { nodeId, phase: 'working', progress: 0 } });
  try {
    const out = await keySrc(src, options, true);
    const now = useStore.getState().doc?.get(nodeId);
    if (now?.type !== 'image' || now.src !== src) throw new Error('The image changed while removing its background — try again');
    if (await commit('Remove colour background', [{ op: 'update', id: nodeId, patch: { src: out.png } }])) toast(out.usedModel ? 'No flat colour found — removed with the model' : 'Background removed');
  } catch (e) {
    toast((e as Error).message, 'error');
  } finally {
    useStore.setState({ bgJob: null });
  }
}
