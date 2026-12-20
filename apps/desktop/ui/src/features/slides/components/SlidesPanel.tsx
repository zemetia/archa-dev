import { Panel } from '@archa/ui-kit';
import { useSlides } from '../hooks/useSlides';

export function SlidesPanel() {
  const { documentId, slides, error } = useSlides();
  return (
    <Panel title="Slides">
      {error && <p className="mb-2 text-danger">{error}</p>}
      {!documentId && 'Select a document in Canvas first.'}
      {documentId && slides.length === 0 && !error && 'This document has no slides yet.'}
      {slides.length > 0 && slides.map((sl) => sl.name).join(', ')}
    </Panel>
  );
}
