import { useCallback } from 'react';
import { agentChatApi } from '../api/agentChatApi';
import { useAgentChatStore } from '../state/agentChatStore';

export function useAgentChat() {
  const { lines, push } = useAgentChatStore();
  const send = useCallback(
    async (prompt: string) => {
      push({ from: 'you', text: prompt });
      try {
        push({ from: 'agent', text: await agentChatApi.run(prompt) });
      } catch (e) {
        push({ from: 'system', text: e instanceof Error ? e.message : String(e) });
      }
    },
    [push],
  );
  return { lines, send };
}
