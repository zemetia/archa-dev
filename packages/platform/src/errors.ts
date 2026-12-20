/** An error from the host (`ApiError`): `code` is the stable code (`not_found`, `export`, `not_implemented`, ...). */
export class PlatformError extends Error {
  constructor(
    readonly code: string,
    message: string,
  ) {
    super(message);
    this.name = 'PlatformError';
  }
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
