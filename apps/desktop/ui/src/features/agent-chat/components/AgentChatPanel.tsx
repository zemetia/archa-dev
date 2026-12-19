import { Button, Panel } from '@archa/ui-kit';
import { useState } from 'react';
import { useAgentChat } from '../hooks/useAgentChat';

export function AgentChatPanel() {
  const { lines, send } = useAgentChat();
  const [draft, setDraft] = useState('');
  return (
    <Panel title="Agent">
      <ul className="mb-3 space-y-1">
        {lines.map((l, i) => (
          <li key={i}>
            <b>{l.from}:</b> {l.text}
          </li>
        ))}
      </ul>
      <input
        className="mr-2 rounded-lg border border-line px-2 py-1"
        value={draft}
        onChange={(e) => setDraft(e.target.value)}
        placeholder="Ask the agent…"
      />
      <Button
        disabled={!draft.trim()}
        onClick={() => {
          void send(draft);
          setDraft('');
        }}
      >
        Send
      </Button>
    </Panel>
  );
}
