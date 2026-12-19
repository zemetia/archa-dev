import { Button, Panel } from '@archa/ui-kit';
import { useDocuments } from '../hooks/useDocuments';

export function CanvasPanel() {
  const { documents, error, create } = useDocuments();
  return (
    <Panel title="Documents">
      {error && <p className="mb-2 text-red-600">{error}</p>}
      <ul className="mb-3 list-disc pl-5">
        {documents.map((d) => (
          <li key={d.id}>{d.title}</li>
        ))}
        {documents.length === 0 && !error && <li className="list-none">No documents yet.</li>}
      </ul>
      <Button onClick={() => void create(`Untitled ${documents.length + 1}`)}>New document</Button>
    </Panel>
  );
}
