/* Pure rules for what the composer's button and Enter key do (send / queue / send now / stop). */

export interface ComposerInput {
  /** The conversation has a turn running. */
  running: boolean;
  /** The editor holds text, an image or a component badge. */
  hasContent: boolean;
  /** Messages waiting in this conversation. */
  queued: number;
}

export type PrimaryAction = 'send' | 'send-now' | 'stop';

/** The round button: Send when idle, "send now" when typing during a run, Stop when empty during a run. */
export function primaryAction({ running, hasContent }: ComposerInput): PrimaryAction {
  if (!running) return 'send';
  return hasContent ? 'send-now' : 'stop';
}

export type EnterAction = 'send' | 'queue' | 'send-now' | 'none';

/** Enter sends (idle) or queues (running); Ctrl/Cmd+Enter during a run interrupts and sends now. */
export function enterAction(
  { running, hasContent }: ComposerInput,
  modifier: boolean,
): EnterAction {
  if (!hasContent) return 'none';
  if (!running) return 'send';
  return modifier ? 'send-now' : 'queue';
}

/** Stop comes with "clear queue" only when something waits. */
export const offersClearQueue = ({ running, queued }: ComposerInput): boolean =>
  running && queued > 0;
