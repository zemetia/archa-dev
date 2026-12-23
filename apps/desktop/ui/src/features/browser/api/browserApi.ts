import type { ImportCaptureRequest } from '@archa/bindings';
import { getPlatform } from '@archa/platform';

export interface BrowserTabInfo {
  id: string;
  title: string;
  url: string;
  loading: boolean;
  canGoBack: boolean;
  canGoForward: boolean;
}

export interface BrowserViewState {
  tabs: BrowserTabInfo[];
  activeId: string | null;
  agent: { name: string; action: string; ts: number } | null;
  emulated: { width: number; height: number } | null;
}

export const browserApi = {
  state: () => getPlatform().browser.getState(),
  setBounds: (rect: { x: number; y: number; width: number; height: number } | null) =>
    getPlatform().browser.setBounds(rect),
  navigate: (url: string) => getPlatform().browser.navigate(url),
  snapshot: () => getPlatform().browser.snapshot(),
  ui: (action: string, arg?: string) => getPlatform().browser.ui(action, arg),
  importCapture: (request: ImportCaptureRequest) => getPlatform().browser.importCapture(request),
  onState: (cb: (state: BrowserViewState) => void) =>
    getPlatform().browser.onState((raw) => cb(raw as BrowserViewState)),
};
