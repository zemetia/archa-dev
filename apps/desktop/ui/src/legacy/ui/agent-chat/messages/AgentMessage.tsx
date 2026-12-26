import { cn } from '../../controls';
import { Markdown } from '../../Markdown';
import { personaBg } from '../../persona';

const AGENT_DOT: Record<string, string> = { claude: 'bg-claude', agy: 'bg-agy', codex: 'bg-codex' };

export function AgentMessage({
  agent,
  persona,
  label,
  text,
  streaming,
}: {
  agent: string;
  persona?: string;
  label: string;
  text: string;
  streaming?: boolean;
}) {
  return (
    <div className="break-words px-1 text-[12.5px] leading-relaxed text-fg">
      <span className="mb-0.5 flex items-center gap-1.5 text-[10.5px] font-semibold uppercase tracking-wide text-fg-muted">
        <span className={cn('h-1.5 w-1.5 rounded-full', persona ? personaBg(persona) : AGENT_DOT[agent] ?? 'bg-agent')} />
        {persona ?? label}
        {persona && <span className="font-normal normal-case tracking-normal text-fg-subtle">· {label}</span>}
      </span>
      <Markdown text={text} />
      {streaming && <span className="inline-block h-3 w-1.5 animate-pulse rounded-sm bg-agent align-middle" />}
    </div>
  );
}
