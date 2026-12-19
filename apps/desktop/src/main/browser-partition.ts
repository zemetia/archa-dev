/**
 * The agent browser's storage partition (blueprint BROWSER → Sessions). The `persist:` prefix keeps cookies,
 * localStorage, IndexedDB and the HTTP cache on disk under the user-data folder; every window's browser uses this one,
 * so a sign-in made anywhere holds in all windows and after a restart. Never an in-memory (`archa-browser`) or per-window name.
 */
export const BROWSER_PARTITION = 'persist:archa-browser';
