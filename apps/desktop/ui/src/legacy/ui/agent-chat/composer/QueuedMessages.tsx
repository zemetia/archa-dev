import { useEffect, useState } from 'react';
import { Check, CornerDownLeft, Pencil, Play, Trash2, X } from 'lucide-react';
import { toast, useStore } from '../../../lib/store';

/**
 * Messages sent while the agent works wait here, pinned above the composer, in the order they were sent.
 * Each can be edited, removed, or sent now (stops the running turn, then runs it). After a failed or
 * stopped turn the queue pauses: nothing is sent until the person resumes it or clears it.
 */
export function QueuedMessages({ threadId, persona }: { threadId: string; persona: string }) {
  const client = useStore((s) => s.client);
  const items = useStore((s) => s.chatQueue[threadId]);
  const paused = useStore((s) => !!s.chatQueuePaused[threadId]);
  const [editing, setEditing] = useState<{ id: string; text: string } | null>(null);

  useEffect(() => {
    if (!client) return;
    let live = true;
    client
      .call('chat.queued', { threadId })
      .then((list) => {
        if (live) {
          useStore.setState((s) => ({
            chatQueue: list.length
              ? { ...s.chatQueue, [threadId]: list }
              : Object.fromEntries(Object.entries(s.chatQueue).filter(([k]) => k !== threadId)),
          }));
        }
      })
      .catch(() => {
        /* older core without queue list: events still fill it */
      });
    return () => {
      live = false;
    };
  }, [client, threadId]);

  if (!items?.length) return null;
  const fail = (e: Error) => toast(e.message, 'error');
  const act = (method: 'chat.sendQueued' | 'chat.unqueue', id: string) =>
    client?.call(method, { threadId, id }).catch(fail);
  const thread = (method: 'chat.resumeQueue' | 'chat.clearQueue') =>
    client?.call(method, { threadId }).catch(fail);
  const saveEdit = () => {
    if (!editing) return;
    const text = editing.text.trim();
    if (text) void client?.call('chat.editQueued', { threadId, id: editing.id, text }).catch(fail);
    setEditing(null);
  };

  return (
    <div className="mb-1.5 space-y-1">
      <div className="flex items-center gap-2 px-1 text-[10.5px] text-fg-subtle">
        <span className="flex-1 whitespace-nowrap">
          {paused ? `Paused · ${items.length} waiting` : `Queued · ${items.length}`}
        </span>
        {paused && (
          <button
            type="button"
            title="Send the next queued message"
            onClick={() => void thread('chat.resumeQueue')}
            className="flex h-5 items-center gap-1 whitespace-nowrap rounded-md bg-agent px-1.5 font-medium text-fg hover:opacity-90"
          >
            <Play size={10} />
            Resume queue
          </button>
        )}
        <button
          type="button"
          title="Remove every queued message"
          onClick={() => void thread('chat.clearQueue')}
          className="flex h-5 items-center gap-1 whitespace-nowrap rounded-md px-1.5 hover:bg-panel-3 hover:text-fg"
        >
          <Trash2 size={10} />
          Clear queue
        </button>
      </div>
      {items.map((q, i) => (
        <div key={q.id} className="flex items-start gap-2 rounded-xl border border-line bg-panel-2 py-1.5 pl-2.5 pr-1.5">
          <span className="min-w-0 flex-1">
            {editing?.id === q.id ? (
              <textarea
                autoFocus
                value={editing.text}
                rows={2}
                onChange={(e) => setEditing({ id: q.id, text: e.target.value })}
                onKeyDown={(e) => {
                  e.stopPropagation();
                  if (e.key === 'Enter' && !e.shiftKey) {
                    e.preventDefault();
                    saveEdit();
                  } else if (e.key === 'Escape') setEditing(null);
                }}
                className="w-full resize-none rounded-md border border-line bg-panel px-1.5 py-1 text-[12px] leading-snug text-fg outline-none focus:border-accent/60"
              />
            ) : (
              <span className="line-clamp-2 text-[12px] leading-snug text-fg-muted">{q.text}</span>
            )}
            <span className="text-[10.5px] text-fg-subtle">
              {paused
                ? `${i + 1} in line`
                : i === 0
                  ? `Runs when ${persona} finishes`
                  : `Waiting · ${i + 1} in line`}
              {q.images?.length
                ? ` · ${q.images.length} image${q.images.length > 1 ? 's' : ''}`
                : ''}
            </span>
          </span>
          {editing?.id === q.id ? (
            <button
              type="button"
              title="Save (Enter)"
              onClick={saveEdit}
              className="flex h-6 w-6 shrink-0 items-center justify-center rounded-md text-fg-subtle hover:bg-panel-3 hover:text-fg"
            >
              <Check size={12} />
            </button>
          ) : (
            <button
              type="button"
              title="Edit this message"
              onClick={() => setEditing({ id: q.id, text: q.text })}
              className="flex h-6 w-6 shrink-0 items-center justify-center rounded-md text-fg-subtle hover:bg-panel-3 hover:text-fg"
            >
              <Pencil size={12} />
            </button>
          )}
          <button
            type="button"
            title={`Send now — stops ${persona}'s current turn and runs this next`}
            onClick={() => void act('chat.sendQueued', q.id)}
            className="flex h-6 shrink-0 items-center gap-1 rounded px-1 text-[11px] font-medium text-fg-subtle underline-offset-2 transition-colors hover:text-fg hover:underline focus-visible:text-fg focus-visible:underline focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-accent"
          >
            Send
            <CornerDownLeft size={11} aria-hidden />
          </button>
          <button
            type="button"
            title="Remove from the queue"
            onClick={() => void act('chat.unqueue', q.id)}
            className="flex h-6 w-6 shrink-0 items-center justify-center rounded-md text-fg-subtle hover:bg-panel-3 hover:text-fg"
          >
            <X size={12} />
          </button>
        </div>
      ))}
    </div>
  );
}
