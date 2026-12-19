import { Panel } from '@archa/ui-kit';
import { useSlides } from '../hooks/useSlides';

export function SlidesPanel() {
  const { slides } = useSlides();
  return (
    <Panel title="Slides">
      {slides.length === 0
        ? 'Open a document to see its slides.'
        : slides.map((s) => s.name).join(', ')}
    </Panel>
  );
}
