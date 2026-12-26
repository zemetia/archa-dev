import { Timer, UserRound } from 'lucide-react';
import { formatElapsed } from '@archa/protocol';
import { assetUrl } from '../../../lib/asset-urls';
import { StepRow, type TimelineItem } from '../steps';
import { AgentMessage } from './AgentMessage';

/** Renders `/skill` mentions and inline `[Image #N]` badges inside a sent user message. */
function UserMessageText({ text }: { text: string }) {
  const parts = text.split(/(\[Image #\d+\]|(?:^|\s)\/[a-z0-9][a-z0-9-]*)/gi);
  return parts.map((p, i) => {
    if (i % 2 === 0) return p;
    if (/^\[Image #\d+\]$/i.test(p)) {
      return (
        <span
          key={i}
          className="mx-0.5 inline-flex items-center rounded bg-panel-2 px-1 py-px font-mono text-[10.5px] font-medium text-fg-muted ring-1 ring-line"
        >
          {p}
        </span>
      );
    }
    return (
      <span key={i} className="whitespace-nowrap font-medium text-accent-fg">
        {p}
      </span>
    );
  });
}

export function MessageItem({
  message: m,
  runningRunId,
  agentLabel,
}: {
  message: TimelineItem;
  runningRunId: string | null;
  agentLabel: (id: string) => string;
}) {
  if (m.role === 'user') {
    return (
      <div className="ml-6 rounded-xl rounded-br-sm bg-accent-soft px-3 py-2 text-[12.5px] leading-relaxed text-fg">
        {m.images?.length ? (
          <div className="mb-1.5 flex flex-wrap gap-1.5">
            {m.images.map((src, i) => (
              <img
                key={i}
                src={assetUrl(src, m.docId, 'data')}
                alt={`Image #${i + 1}`}
                className="h-16 max-w-[120px] rounded-md border border-line object-cover"
              />
            ))}
          </div>
        ) : null}
        <UserMessageText text={m.text} />
      </div>
    );
  }
  if (m.role === 'agent') {
    return <AgentMessage agent={m.agent} persona={m.persona} label={agentLabel(m.agent)} text={m.text} />;
  }
  if (m.role === 'tool') {
    return <StepRow m={m} pending={!!runningRunId && !!m.callId && m.runId === runningRunId && m.result === undefined} />;
  }
  if (m.role === 'status' && m.elapsedMs !== undefined) {
    return (
      <div title={`This turn took ${formatElapsed(m.elapsedMs)}`} className="flex items-center gap-1.5 px-1 text-[11px] tabular-nums text-fg-subtle">
        <Timer size={11} className="shrink-0" />
        <span className="truncate">{m.text}</span>
      </div>
    );
  }
  if (m.role === 'status') {
    return (
      <div className="flex items-center gap-1.5 px-1 text-[11px] text-fg-subtle">
        <UserRound size={11} className="shrink-0" />
        <span className="truncate">{m.text}</span>
      </div>
    );
  }
  if (m.role === 'error') {
    return <div className="whitespace-pre-wrap rounded-lg bg-danger/10 px-3 py-2 text-[12px] text-danger">{m.text}</div>;
  }
  return null;
}
