/** Render quality mode: `'interactive'` skips expensive blur/shadow passes during active drag/zoom. */
export type DrawQuality = 'full' | 'interactive';

let drawQuality: DrawQuality = 'full';

export const setDrawQuality = (q: DrawQuality): void => {
  drawQuality = q;
};

export const getDrawQuality = (): DrawQuality => drawQuality;
