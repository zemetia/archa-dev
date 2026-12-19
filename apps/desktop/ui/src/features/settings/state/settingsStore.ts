import { create } from 'zustand';

interface SettingsState {
  updateMessage: string;
  setUpdateMessage: (m: string) => void;
}

export const useSettingsStore = create<SettingsState>((set) => ({
  updateMessage: '',
  setUpdateMessage: (updateMessage) => set({ updateMessage }),
}));
