import { type ReactNode, useEffect, useState } from 'react';
import { AgentChatPanel } from '../features/agent-chat';
import { BrowserPanel } from '../features/browser';
import { CanvasPanel } from '../features/canvas';
import { ExportPanel } from '../features/export';
import { SettingsPanel } from '../features/settings';
import { SlidesPanel } from '../features/slides';

export interface Route {
  path: string;
  label: string;
  element: () => ReactNode;
}

/** One entry per feature. Hash routing: no server needed in the packaged app. */
export const routes: Route[] = [
  { path: 'canvas', label: 'Canvas', element: () => <CanvasPanel /> },
  { path: 'slides', label: 'Slides', element: () => <SlidesPanel /> },
  { path: 'agent', label: 'Agent', element: () => <AgentChatPanel /> },
  { path: 'export', label: 'Export', element: () => <ExportPanel /> },
  { path: 'browser', label: 'Browser', element: () => <BrowserPanel /> },
  { path: 'settings', label: 'Settings', element: () => <SettingsPanel /> },
];

const read = () => window.location.hash.replace(/^#\/?/, '') || 'canvas';

export function useRoute(): Route {
  const [path, setPath] = useState(read);
  useEffect(() => {
    const on = () => setPath(read());
    window.addEventListener('hashchange', on);
    return () => window.removeEventListener('hashchange', on);
  }, []);
  return routes.find((r) => r.path === path) ?? (routes[0] as Route);
}
