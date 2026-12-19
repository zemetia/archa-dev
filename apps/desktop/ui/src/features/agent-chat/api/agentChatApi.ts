import { getPlatform } from '@archa/platform';

export const agentChatApi = {
  run: (prompt: string) => getPlatform().agent.run({ prompt, model: null, document: null }),
};
