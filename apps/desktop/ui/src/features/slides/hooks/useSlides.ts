import { slidesApi } from '../api/slidesApi';
import { useSlidesStore } from '../state/slidesStore';

export function useSlides() {
  const { slides, setSlides } = useSlidesStore();
  return { slides: slidesApi.fromDocument(slides), setSlides };
}
