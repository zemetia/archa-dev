import { z } from 'zod';

/*
 * App updates (blueprint APP_UI/ updates doc): main owns the state machine, every window gets the
 * same state pushed over `update:state`. Validated in the renderer before it is used.
 */

export const updateStateSchema = z.object({
  /** disabled: dev build / opted out; idle: nothing known yet; ready: downloaded, waiting for a restart. */
  status: z.enum(['disabled', 'idle', 'checking', 'up-to-date', 'downloading', 'ready', 'error']),
  currentVersion: z.string(),
  /** The newer version being downloaded or ready. */
  version: z.string().optional(),
  /** Download progress 0-100. */
  percent: z.number().min(0).max(100).optional(),
  /** Release notes of `version` as Markdown-ish text. */
  notes: z.string().optional(),
  /** When the last check finished (ms since epoch). */
  checkedAt: z.number().optional(),
  /** Set only for a failed manual check; background failures are logged, not shown. */
  error: z.string().optional(),
  /** Why updates are off (status "disabled"). */
  reason: z.string().optional(),
});
export type UpdateState = z.infer<typeof updateStateSchema>;
