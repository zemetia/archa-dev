import { create } from 'zustand';

export interface ChatLine {
  from: 'you' | 'agent' | 'system';
  text: string;
}

interface ChatState {
  lines: ChatLine[];
  push: (line: ChatLine) => void;
}

export const useAgentChatStore = create<ChatState>((set) => ({
  lines: [],
  push: (line) => set((s) => ({ lines: [...s.lines, line] })),
}));
