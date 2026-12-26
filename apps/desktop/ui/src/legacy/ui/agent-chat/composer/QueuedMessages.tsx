import { useEffect } from 'react';
import { X, Zap } from 'lucide-react';
import { toast, useStore } from '../../../lib/store';

/**
 * Messages sent while the agent works wait here, pinned above the composer, until their turn starts.
 * Send interrupts the running turn and runs that message next; X drops it.
 */
export function QueuedMessages({ threadId, persona }: { threadId: string; persona: string }) {
  const client = useStore((s) => s.client);
  const items = useStore((s) => s.chatQueue[threadId]);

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
  const act = (method: 'chat.sendQueued' | 'chat.unqueue', id: string) =>
    client?.call(method, { threadId, id }).catch((e: Error) => toast(e.message, 'error'));

  return (
    <div className="mb-1.5 space-y-1">
      {items.map((q, i) => (
        <div key={q.id} className="flex items-start gap-2 rounded-xl border border-line bg-panel-2 py-1.5 pl-2.5 pr-1.5">
          <span className="min-w-0 flex-1">
            <span className="line-clamp-2 text-[12px] leading-snug text-fg-muted">{q.text}</span>
            <span className="text-[10.5px] text-fg-subtle">
              {i === 0 ? `Runs when ${persona} finishes` : `Waiting · ${i + 1} in line`}
              {q.images?.length ? ` · ${q.images.length} image${q.images.length > 1 ? 's' : ''}` : ''}
            </span>
          </span>
          <button
            type="button"
            title={`Send now — stops ${persona}'s current turn and runs this next`}
            onClick={() => void act('chat.sendQueued', q.id)}
            className="flex h-6 shrink-0 items-center gap-1 rounded-md bg-agent px-2 text-[11px] font-medium text-fg hover:opacity-90"
          >
            <Zap size={11} />
            Send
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
