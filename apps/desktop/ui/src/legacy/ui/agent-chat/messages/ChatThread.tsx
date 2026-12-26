import { useEffect, useMemo, useRef, type ReactNode } from 'react';
import { ArrowLeft, Copy, History, Loader2, Network, Sparkles, SquarePen, Timer } from 'lucide-react';
import { chatThreads, TASK_PROFILES, threadOf } from '@archa/protocol';
import { runOfThread, toast, useStore } from '../../../lib/store';
import { ArchaLogo } from '../../ArchaLogo';
import { cn } from '../../controls';
import { personaBg } from '../../persona';
import { LiveThinking, PlanCard, resolvePlanState, Turn, turnsOf, type TimelineItem } from '../steps';
import { AgentMessage } from './AgentMessage';
import { Elapsed } from './Elapsed';
import { MessageItem } from './MessageItem';

const TEAM_SUGGESTIONS = [
  'Research three SaaS pricing pages, then design ours: hero, tiers, FAQ and footer in parallel',
  'A landing page for a coffee brand — one worker per section, same style',
  'A mobile banking app: onboarding, home and transfer screens built side by side',
];

const SUGGESTIONS = [
  'A pricing page with three tiers and a monthly / yearly toggle',
  'A mobile onboarding flow, three screens, auto-layout',
  'A dark analytics dashboard with KPI cards and a revenue chart',
  'A landing hero for an industrial estate, bold type, one CTA',
];

function Hint({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div className="px-0.5">
      <div className="mb-1 text-[12px] font-semibold text-fg">{title}</div>
      <div className="text-[11.5px] leading-relaxed text-fg-subtle">{children}</div>
    </div>
  );
}

export function ChatThread({ onFocusComposer }: { onFocusComposer?: () => void }) {
  const info = useStore((s) => s.info);
  const chat = useStore((s) => s.chat);
  const activity = useStore((s) => s.activity);
  const docId = useStore((s) => s.activeDocId);
  const runs = useStore((s) => s.runs);
  const agents = useStore((s) => s.agents);
  const thread = useStore((s) => s.chatThread);
  const running = runOfThread(runs, thread);
  const live = useStore((s) => (s.chatThread ? s.chatLive[s.chatThread] ?? null : null));
  const showThinking = useStore((s) => s.showThinking);
  const thinking = useStore((s) => (s.chatThread && s.showThinking ? s.chatThinking[s.chatThread] ?? null : null));
  const others = Object.values(runs).filter((r) => r.docId === docId && r.threadId !== thread);
  const end = useRef<HTMLDivElement>(null);
  const scroller = useRef<HTMLDivElement>(null);
  const stick = useRef(true);
  const agentLabel = (id: string) => info?.agents.find((a) => a.id === id)?.label ?? id;

  const latest = chat.at(-1);
  const meta = useMemo(() => (thread ? chatThreads(chat.filter((c) => threadOf(c) === thread))[0] : undefined), [chat, thread]);
  const title = meta?.title ?? null;
  const persona = running?.persona ?? meta?.persona;
  const role = meta?.orchestra;
  const leadId = role ? ('lead' in role ? thread : role.parent) : null;
  const leadName = useMemo(
    () => (role && 'parent' in role ? chatThreads(chat.filter((c) => threadOf(c) === role.parent))[0]?.persona : undefined),
    [chat, role],
  );
  const teamSize = useMemo(
    () => (leadId ? new Set(chat.filter((c) => c.orchestra && 'parent' in c.orchestra && c.orchestra.parent === leadId).map(threadOf)).size : 0),
    [chat, leadId],
  );
  const mode = useStore((s) => s.chatMode);

  const items = useMemo(() => {
    const own = chat.filter((c) => thread !== null && threadOf(c) === thread).map((c) => ({ ...c, nodeIds: [] as string[] }));
    const current = thread === null || (latest && threadOf(latest) === thread);
    const listen = !current
      ? []
      : activity
          .filter((a) => a.docId === docId && a.author.kind === 'agent' && !a.runId && !chat.some((c) => Math.abs(c.ts - a.ts) < 50))
          .map(
            (a): TimelineItem => ({
              id: a.id,
              docId: a.docId,
              runId: '',
              ts: a.ts,
              role: a.tool === 'say' ? 'agent' : 'tool',
              agent: a.author.id.split(':')[0]!,
              persona: a.author.name,
              text: a.tool === 'say' ? a.text : `${a.tool} · ${a.text}`,
              nodeIds: a.nodeIds,
            }),
          );
    return [...own, ...listen].sort((a, b) => a.ts - b.ts);
  }, [chat, activity, docId, thread, latest]);

  useEffect(() => {
    if (stick.current) void end.current?.scrollIntoView({ block: 'end' });
  }, [items, live?.text.length, thinking?.text.length]);
  useEffect(() => {
    stick.current = true;
  }, [thread]);

  const onScroll = () => {
    const el = scroller.current;
    if (el) stick.current = el.scrollHeight - el.scrollTop - el.clientHeight < 48;
  };

  const turns = useMemo(() => turnsOf(items), [items]);
  const activePlan = useMemo(() => {
    for (let i = turns.length - 1; i >= 0; i--) {
      const t = turns[i]!;
      if (!t.runId) continue;
      const plan = resolvePlanState(t.items, running?.runId === t.runId);
      if (plan) return plan;
    }
    return null;
  }, [turns, running?.runId]);
  const hasRunOutput = !!running && items.some((m) => m.runId === running.runId && (m.role === 'agent' || m.role === 'tool' || m.role === 'thinking'));
  const startLabel = running?.size ? `Starting · ${TASK_PROFILES[running.size].label}…` : 'Starting…';
  const renderMessage = (m: TimelineItem) => (
    <MessageItem message={m} runningRunId={running?.runId ?? null} agentLabel={agentLabel} />
  );
  const mcpLine = info ? `claude mcp add archadev -- ${info.mcpCommand.map((p) => (p.includes(' ') ? `"${p}"` : p)).join(' ')}` : '';

  return (
    <div className="flex min-h-0 flex-1 flex-col border-t border-line">
      <div className="flex h-10 shrink-0 items-center gap-2 px-4">
        {role && 'parent' in role && (
          <button
            type="button"
            title={`Back to ${leadName ?? 'the lead'}'s chat`}
            onClick={() => useStore.setState({ chatThread: role.parent })}
            className="-ml-2 flex h-7 w-7 shrink-0 items-center justify-center rounded-lg text-fg-subtle hover:bg-panel-2 hover:text-fg"
          >
            <ArrowLeft size={14} />
          </button>
        )}
        {persona && (
          <span
            title="Session name — its cursor on the canvas has this colour"
            className="flex shrink-0 items-center gap-1 rounded-full bg-panel-2 px-1.5 py-0.5 text-[10.5px] font-medium text-fg-muted"
          >
            <span className={cn('h-1.5 w-1.5 rounded-full', personaBg(persona))} />
            {persona}
          </span>
        )}
        <span className="min-w-0 truncate text-[12.5px] font-semibold" title={title ?? undefined}>
          {title ?? 'New chat'}
        </span>
        <div className="flex-1" />
        {agents.length > 0 && (
          <span
            title={agents.map((a) => a.name).join(', ')}
            className="flex shrink-0 items-center gap-1.5 whitespace-nowrap rounded-full bg-agent/15 px-2 py-0.5 text-[10.5px] font-medium text-agent"
          >
            <span className="h-1.5 w-1.5 animate-pulse rounded-full bg-agent" />
            {agents.length}&nbsp;live
          </span>
        )}
        {leadId && (
          <button
            type="button"
            title="Team view — the lead and its workers"
            onClick={() => useStore.setState({ orchestraView: leadId })}
            className="flex h-7 shrink-0 items-center gap-1 rounded-lg bg-accent-soft px-2 text-[11px] font-medium text-accent-fg hover:bg-accent/30"
          >
            <Network size={13} />
            {teamSize > 0 ? teamSize : 'Team'}
          </button>
        )}
        <button
          type="button"
          title="Chat history"
          onClick={() => useStore.setState({ leftTab: 'history' })}
          className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg text-fg-subtle hover:bg-panel-2 hover:text-fg"
        >
          <History size={14} />
        </button>
        <button
          type="button"
          title="New chat"
          onClick={() => {
            useStore.setState({ chatThread: null });
            onFocusComposer?.();
          }}
          className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg text-fg-subtle hover:bg-panel-2 hover:text-fg"
        >
          <SquarePen size={14} />
        </button>
      </div>
      {others.length > 0 && (
        <div className="flex shrink-0 flex-wrap gap-1 px-3 pb-2">
          {others.map((r) => (
            <button
              key={r.runId}
              type="button"
              title="Working in parallel — open this conversation"
              onClick={() => useStore.setState({ chatThread: r.threadId })}
              className="flex items-center gap-1 rounded-full border border-line px-2 py-0.5 text-[10.5px] text-fg-muted hover:bg-panel-2 hover:text-fg"
            >
              <span className={cn('h-1.5 w-1.5 animate-pulse rounded-full', personaBg(r.persona))} />
              {r.persona}
            </button>
          ))}
        </div>
      )}
      {activePlan && <PlanCard plan={activePlan} sticky />}
      <div ref={scroller} onScroll={onScroll} className="min-h-0 flex-1 select-text space-y-2 overflow-y-auto px-3 pb-3 pt-2 [overflow-anchor:none]">
        {items.length === 0 && (
          <div className="space-y-5 px-1 pt-6">
            <div>
              <div className="mb-3 flex items-center gap-2">
                <span className="flex h-7 w-7 items-center justify-center rounded-lg bg-accent-soft">
                  <ArchaLogo size={20} />
                </span>
                <span className="text-[14px] font-semibold tracking-tight">
                  {mode === 'orchestrate' ? 'What should your team build?' : 'What should your agent design?'}
                </span>
              </div>
              {mode === 'orchestrate' && (
                <p className="mb-3 text-[11.5px] leading-relaxed text-fg-subtle">
                  Orchestrate: the agent you talk to leads. It splits the work and sends other agents to research or build different sections at the same time, then checks and joins the result.
                </p>
              )}
              <div className="flex flex-col items-start gap-1.5">
                {(mode === 'orchestrate' ? TEAM_SUGGESTIONS : SUGGESTIONS).map((t) => (
                  <button
                    key={t}
                    type="button"
                    onClick={() => {
                      useStore.setState({ chatDraft: t });
                      onFocusComposer?.();
                    }}
                    className="group flex max-w-full items-center gap-2 rounded-lg border border-line px-2.5 py-1.5 text-left text-[12px] text-fg-muted transition-colors hover:border-accent/50 hover:bg-accent-soft hover:text-fg"
                  >
                    <Sparkles size={12} className="shrink-0 text-fg-subtle group-hover:text-accent-fg" />
                    <span className="truncate">{t}</span>
                  </button>
                ))}
              </div>
            </div>
            <Hint title="It checks its own work">Your installed agent builds with auto-layout frames, screenshots the result and fixes what the checks report, live on this canvas.</Hint>
            <Hint title="Bring your terminal agent">
              Connect Claude Code once, then ask it to design in ArchaDev from any terminal:
              {mcpLine && (
                <button
                  type="button"
                  onClick={() => {
                    void navigator.clipboard.writeText(mcpLine);
                    toast('Copied');
                  }}
                  className="mt-2 flex w-full items-start gap-2 rounded-lg bg-panel-2 p-2 text-left font-mono text-[10.5px] leading-relaxed text-fg-muted hover:text-fg"
                >
                  <span className="min-w-0 flex-1 break-all">{mcpLine}</span>
                  <Copy size={12} className="mt-0.5 shrink-0" />
                </button>
              )}
            </Hint>
            <Hint title="Stays on this machine">
              Everything is local. Save as <span className="font-mono text-fg-muted">.archa</span> with Ctrl+S.
            </Hint>
          </div>
        )}
        {turns.map((t) =>
          t.runId ? (
            <div key={t.key} className="space-y-2">
              <Turn items={t.items} running={running?.runId === t.runId} showThinking={showThinking} render={renderMessage} />
            </div>
          ) : (
            <div key={t.key}>{renderMessage(t.items[0]!)}</div>
          ),
        )}
        {thinking && running && thinking.runId === running.runId && <LiveThinking text={thinking.text} startedAt={thinking.startedAt} />}
        {live && <AgentMessage agent={live.agent} persona={persona} label={agentLabel(live.agent)} text={live.text} streaming />}
        {running && !live && !thinking && (
          <div className="flex items-center gap-2 px-1 text-[12px] text-agent">
            <Loader2 size={13} className="animate-spin" />
            {hasRunOutput ? `${running.persona} is working on the canvas…` : startLabel}
            <Elapsed since={running.startedAt} />
          </div>
        )}
        {running && live && (
          <div className="flex items-center gap-1.5 px-1 text-[11px] text-fg-subtle">
            <Timer size={11} className="shrink-0" />
            Working
            <Elapsed since={running.startedAt} />
          </div>
        )}
        <div ref={end} />
      </div>
    </div>
  );
}
