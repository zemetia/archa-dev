import { MessageSquare, Network } from 'lucide-react';
import type { ChatMode } from '@archa/protocol';
import { Dropdown, type DropdownOption } from '../../Dropdown';

const MODE_OPTIONS: Array<DropdownOption<ChatMode>> = [
  {
    value: 'chat',
    label: 'Chat',
    description: 'One agent designs',
  },
  {
    value: 'orchestrate',
    label: 'Orchestrate',
    description: 'Lead agent splits work across a team',
  },
];

/**
 * Chat / Orchestrate selector as a compact dropdown.
 * Fixed once a thread starts (shows a small read-only tag for Orchestrate / Worker threads).
 */
export function ModeDropdown({
  mode,
  locked,
  worker,
  onChange,
}: {
  mode: ChatMode;
  locked: boolean;
  worker: boolean;
  onChange: (m: ChatMode) => void;
}) {
  if (locked) {
    if (mode === 'chat' && !worker) return null;
    return (
      <span
        title={worker ? 'A worker in an orchestrated team' : 'This chat leads a team of agents'}
        className="flex h-6 shrink-0 items-center gap-1 rounded-md bg-accent-soft px-1.5 text-[11px] font-medium text-accent-fg"
      >
        <Network size={11} />
        {worker ? 'Worker' : 'Orchestrate'}
      </span>
    );
  }

  return (
    <span className="flex h-6 shrink-0 items-center rounded-md border border-line bg-panel px-0.5">
      {mode === 'orchestrate' ? (
        <Network size={11} className="ml-1 shrink-0 text-accent-fg" />
      ) : (
        <MessageSquare size={11} className="ml-1 shrink-0 text-fg-muted" />
      )}
      <Dropdown
        value={mode}
        options={MODE_OPTIONS}
        onChange={onChange}
        title="Conversation mode"
        header="Mode"
        menuWidth={240}
        className="text-[11px]"
      />
    </span>
  );
}
