import type { ReactNode } from 'react';

export type ToastTone = 'info' | 'success' | 'error';

const tones: Record<ToastTone, string> = {
  info: 'border-line text-ink',
  success: 'border-success text-success',
  error: 'border-danger text-danger',
};

/** Presentational only: the owning feature decides when to show it and for how long. */
export function Toast({ tone = 'info', children }: { tone?: ToastTone; children: ReactNode }) {
  return (
    <div
      role={tone === 'error' ? 'alert' : 'status'}
      className={`w-full rounded-lg border bg-surface px-3 py-2 text-sm shadow ${tones[tone]}`}
    >
      {children}
    </div>
  );
}
