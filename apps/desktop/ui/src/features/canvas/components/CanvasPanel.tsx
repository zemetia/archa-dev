import { Button, Panel } from '@archa/ui-kit';
import { useDocuments } from '../hooks/useDocuments';

export function CanvasPanel() {
  const { documents, error, selectedId, create, select } = useDocuments();
  return (
    <Panel title="Documents">
      {error && <p className="mb-2 text-danger">{error}</p>}
      <ul className="mb-3 list-disc pl-5">
        {documents.map((d) => (
          <li key={d.id}>
            <button
              type="button"
              className={d.id === selectedId ? 'font-semibold text-accent' : 'text-ink'}
              onClick={() => select(d.id)}
            >
              {d.title}
            </button>
          </li>
        ))}
        {documents.length === 0 && !error && <li className="list-none">No documents yet.</li>}
      </ul>
      <Button onClick={() => void create(`Untitled ${documents.length + 1}`)}>New document</Button>
    </Panel>
  );
}
