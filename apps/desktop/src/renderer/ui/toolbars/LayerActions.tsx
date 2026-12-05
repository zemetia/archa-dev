import { ArrowDown, ArrowUp, Copy, Lock, LockOpen, Trash2 } from 'lucide-react';
import { deleteSelection, duplicate, reorder } from '../../lib/commands';
import { patchNodes } from '../inspector/shared';
import { useStore } from '../../lib/store';
import { Toggle } from './parts';

/** The end of every element toolbar: layer order, lock, duplicate, delete (the selection, one undo step each). */
export function LayerActions() {
  const doc = useStore((s) => s.doc);
  useStore((s) => s.rev);
  const selection = useStore((s) => s.selection);
  const nodes = doc ? selection.map((id) => doc.get(id)).filter((n) => !!n) : [];
  if (!nodes.length) return null;
  const locked = nodes.every((n) => n.locked);
  const one = nodes.length === 1;
  return (
    <>
      {one && !locked && <Toggle title="Bring forward (Ctrl+])" onClick={() => void reorder(1)}><ArrowUp size={16} /></Toggle>}
      {one && !locked && <Toggle title="Send backward (Ctrl+[)" onClick={() => void reorder(-1)}><ArrowDown size={16} /></Toggle>}
      <Toggle title={locked ? 'Unlock' : 'Lock'} active={locked}
        onClick={() => void patchNodes(nodes.map((n) => n.id), { locked: !locked }, locked ? 'Unlock' : 'Lock')}>{locked ? <Lock size={15} /> : <LockOpen size={15} />}</Toggle>
      {!locked && <Toggle title="Duplicate (Ctrl+D)" onClick={() => void duplicate()}><Copy size={15} /></Toggle>}
      {!locked && <Toggle title="Delete (Del)" onClick={() => void deleteSelection()}><Trash2 size={15} /></Toggle>}
    </>
  );
}
