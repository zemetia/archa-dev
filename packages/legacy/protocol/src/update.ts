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

/** What stops a restart in one window: documents with unsaved changes, chat runs still working. */
export const windowBlockersSchema = z.object({
  window: z.string(),
  unsaved: z.array(z.string()),
  running: z.number().int().min(0),
  /** The window did not answer in time (hung): it may hold unsaved work main cannot see. */
  unresponsive: z.boolean().optional(),
});
export type WindowBlockers = z.infer<typeof windowBlockersSchema>;
export const windowBlockersReplySchema = windowBlockersSchema.omit({ window: true, unresponsive: true });

/** Reply of `update:install`: it went ahead, or these windows must save / wait first. */
export type InstallReply = { installed: boolean; blocked: WindowBlockers[] };
