import { useStore } from '../../lib/store';
import { TextToolbar } from '../TextToolbar';
import { ImageToolbar } from './ImageToolbar';
import { ShapeToolbar } from './ShapeToolbar';
import { EmbedToolbar } from './EmbedToolbar';
import { LayerActions } from './LayerActions';
import { Bar } from './parts';

/*
 * Canva-like top toolbar for whatever is selected (blueprint APP_UI/01, APP_UI/05): text, picture,
 * frame / shape, or website. A locked layer or several layers get the layer actions only.
 */
export function ContextToolbar() {
  const doc = useStore((s) => s.doc);
  useStore((s) => s.rev);
  const selection = useStore((s) => s.selection);
  const editing = useStore((s) => s.editingText);
  const nodes = doc ? selection.map((id) => doc.get(id)).filter((n) => !!n) : [];
  if (!nodes.length) return null;
  const n = nodes[0]!;
  if (nodes.length > 1 || n.locked) return <Bar><LayerActions /></Bar>;
  switch (n.type) {
    case 'text': return <TextToolbar />;
    case 'image': return <ImageToolbar n={n} />;
    case 'frame': case 'rect': case 'ellipse': case 'polygon': case 'sticky': return editing ? null : <ShapeToolbar n={n} />;
    case 'embed': return <EmbedToolbar n={n} />;
    default: return <Bar><LayerActions /></Bar>;
  }
}
