import type { ReactNode } from 'react';

/** Bottom-right column that holds every visible toast, so parallel jobs stack instead of overlapping. */
export function ToastStack({ children }: { children: ReactNode }) {
  return <div className="fixed right-4 bottom-4 z-50 flex w-80 flex-col gap-2">{children}</div>;
}
