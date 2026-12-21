/** Stages are the row numbers of docs/blueprint/04-porting-order.md (1 PDF export ... 8 browser control). */
export type Stage = number;

const logged = new Set<string>();

/** `console.warn` once per capability, so a stubbed call is visible in the console without flooding it. */
export function logOnce(capability: string, stage: Stage): void {
  if (logged.has(capability)) return;
  logged.add(capability);
  console.warn(`[platform] ${capability} is not available yet (stage ${stage}); using a stub.`);
}

export function notAvailableMessage(capability: string, stage: Stage): string {
  return `${capability} is not available yet (stage ${stage})`;
}

/** Error for a stubbed capability. `code` is `not_available`, which the UI shows as the message. */
export class NotAvailableYetError extends Error {
  readonly code = 'not_available';
  constructor(
    readonly capability: string,
    readonly stage: Stage,
  ) {
    super(notAvailableMessage(capability, stage));
    this.name = 'NotAvailableYetError';
  }
}

/** Test seam. */
export function resetLoggedStubs(): void {
  logged.clear();
}
