import { randomPersona } from './personas';

/** One running agent turn. Everything the UI needs to route its events lives here, keyed by run. */
export interface ChatRun {
  runId: string;
  threadId: string;
  docId: string;
  agent: string;
  /** Unique session name of the conversation (stable across its turns). */
  persona: string;
  startedAt: number;
  thinkingStartedAt?: number;
  sawError?: boolean;
  /** The user pressed stop: late events of this run are ignored while the process dies. */
  stopping?: boolean;
  /** The last agent reply shown in this run: the closing `final` repeats it. */
  lastShownText?: string;
}

export interface StartRun {
  docId: string;
  agent: string;
  threadId?: string;
  startedAt?: number;
}

/** A cursor/author identity that is the same for every turn of one conversation. */
export function runAuthor(run: Pick<ChatRun, 'agent' | 'threadId' | 'persona'>) {
  return { kind: 'agent' as const, id: `${run.agent}:${run.threadId}`, name: run.persona };
}

/**
 * Registry of the conversations and runs of one window.
 *
 * - Every run has its own id; agent events are routed by run id, never by "the chat on screen".
 * - A conversation (thread) keeps one persona for its whole life; personas are unique among
 *   the conversations that are known (history) or running.
 */
export function createChatRuns(options: { random?: () => number; newId?: () => string } = {}) {
  const runs = new Map<string, ChatRun>();
  const personas = new Map<string, string>();
  let seq = 0;
  const nextId = options.newId ?? (() => `${Date.now()}-${seq++}`);

  const activePersonas = () => [...runs.values()].map((r) => r.persona);

  function personaFor(threadId: string): string {
    const known = personas.get(threadId);
    if (known) return known;
    const name = randomPersona(personas.values(), activePersonas(), options.random);
    personas.set(threadId, name);
    return name;
  }

  return {
    /** Remembers the persona of a conversation loaded from history. */
    adopt(threadId: string, persona: string | undefined): void {
      if (persona && !personas.has(threadId)) personas.set(threadId, persona);
    },
    personaOf: (threadId: string): string | undefined => personas.get(threadId),
    /**
     * Reserves the conversation a not-yet-sent message will belong to, so the composer can keep
     * one thread id while the user types. Every call without an id is a brand-new conversation.
     */
    reserve(threadId?: string): { threadId: string; persona: string } {
      const tid = threadId?.trim() ? threadId : `thread-${nextId()}`;
      return { threadId: tid, persona: personaFor(tid) };
    },
    /** Opens a run; a missing `threadId` starts a new conversation. */
    start({ docId, agent, threadId, startedAt = Date.now() }: StartRun): ChatRun {
      const tid = threadId?.trim() ? threadId : `thread-${nextId()}`;
      const run: ChatRun = { runId: `run-${nextId()}`, threadId: tid, docId, agent, persona: personaFor(tid), startedAt };
      runs.set(run.runId, run);
      return run;
    },
    get: (runId: string): ChatRun | undefined => runs.get(runId),
    /**
     * The run an agent event belongs to. An event without a run id is attributable only while
     * a single run is active; otherwise it is dropped rather than shown in the wrong conversation.
     */
    resolve(runId: string | undefined): ChatRun | undefined {
      if (runId) return runs.get(runId);
      return runs.size === 1 ? runs.values().next().value : undefined;
    },
    /** Marks a run as being stopped. `false` when it is not running (or already stopping). */
    beginStop(runId: string): boolean {
      const run = runs.get(runId);
      if (!run || run.stopping) return false;
      run.stopping = true;
      return true;
    },
    finish: (runId: string): boolean => runs.delete(runId),
    list: (): ChatRun[] => [...runs.values()],
    forDoc: (docId: string): ChatRun[] => [...runs.values()].filter((r) => r.docId === docId),
    forThread: (threadId: string): ChatRun[] => [...runs.values()].filter((r) => r.threadId === threadId),
  };
}

export type ChatRuns = ReturnType<typeof createChatRuns>;
