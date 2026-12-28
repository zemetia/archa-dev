/** What the chat needs to show a tool call as one step row: its label, input and the agent's one-line reason. */
export type ToolStart = {
  text: string;
  detail?: string;
  /** `why`, `phase`, `step` and `plan` from the call's own arguments. */
  meta?: Record<string, unknown>;
};

export type ToolFinish = { result: string; failed: boolean };

/**
 * Pairs each tool result with the call that started it. The step row keeps the call's label and input and gains the
 * result and how long the call took; without this the result text (often raw JSON) replaced the label in the chat.
 */
export function createToolSteps(now: () => number = Date.now) {
  const open = new Map<string, ToolStart & { startedAt: number }>();
  const key = (runId: string, callId: string) => `${runId}\u0000${callId}`;
  return {
    start(runId: string, callId: string | undefined, call: ToolStart): void {
      if (callId) open.set(key(runId, callId), { ...call, startedAt: now() });
    },
    /** Fields to merge into the step message, or only the result when the call was never seen. */
    finish(runId: string, callId: string, done: ToolFinish): Record<string, unknown> {
      const k = key(runId, callId);
      const call = open.get(k);
      open.delete(k);
      if (!call) return { result: done.result, failed: done.failed };
      return {
        text: call.text,
        ...(call.detail ? { detail: call.detail } : {}),
        ...(call.meta ?? {}),
        result: done.result,
        failed: done.failed,
        durationMs: Math.max(0, now() - call.startedAt),
      };
    },
    /** Drops calls that never got a result (run stopped or failed). */
    clearRun(runId: string): void {
      for (const k of open.keys()) if (k.startsWith(`${runId}\u0000`)) open.delete(k);
    },
  };
}
