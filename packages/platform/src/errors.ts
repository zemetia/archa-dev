/** An error from the host (`ApiError`): `code` is the stable code (`not_found`, `conflict`, `export`, `not_implemented`, ...). */
export class PlatformError extends Error {
  constructor(
    readonly code: string,
    message: string,
  ) {
    super(message);
    this.name = 'PlatformError';
  }
}

/** Returns true when a host error is transient and safe for the UI to retry (e.g. optimistic document `conflict`). */
export function isRetryableError(err: unknown): boolean {
  return err instanceof PlatformError && err.code === 'conflict';
}

/** Thrown by an adapter for a capability it does not have (yet). Callers may catch it to hide UI. */
export class UnsupportedError extends Error {
  constructor(
    readonly capability: string,
    readonly platform: string,
  ) {
    super(`${capability} is not available on ${platform}`);
    this.name = 'UnsupportedError';
  }
}
