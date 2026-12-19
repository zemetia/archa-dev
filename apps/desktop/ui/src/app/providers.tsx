import { type ReactNode, StrictMode } from 'react';

/** Global providers. Platform access is a module singleton (`getPlatform()`), so none needed yet. */
export function AppProviders({ children }: { children: ReactNode }) {
  return <StrictMode>{children}</StrictMode>;
}
