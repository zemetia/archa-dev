import type { Slide } from '@archa/bindings';

/** Slides come from the open document; document loading lives in the canvas feature. */
export const slidesApi = {
  fromDocument: (slides: Slide[]): Slide[] => slides,
};
