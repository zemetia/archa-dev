/**
 * Which project (folder) a document belongs to. The Rust workspace is global, so every window sees every
 * document; a window keeps only the ones of its own context (a project folder, or `null` = the general window).
 *
 * A document belongs to a project when it is a `.archa` file inside `<project>/.design/`, or when a project window
 * created it (recorded in a registry shared by all windows through `localStorage`, which they have in common).
 */
const REGISTRY_KEY = 'archa.docProjects';

const DESIGN_FILE = /^(.*)[\\/]\.design[\\/][^\\/]+$/i;

/** The project folder a `.design/` file belongs to, or null for any other path. */
export function projectOfPath(path: string | null | undefined): string | null {
  const m = path ? DESIGN_FILE.exec(path) : null;
  return m?.[1] ? m[1] : null;
}

function readRegistry(): Record<string, string> {
  try {
    const raw = globalThis.localStorage?.getItem(REGISTRY_KEY);
    const parsed: unknown = raw ? JSON.parse(raw) : {};
    return parsed && typeof parsed === 'object' ? (parsed as Record<string, string>) : {};
  } catch {
    return {};
  }
}

/** Records that a project window owns this document. */
export function tagDocProject(docId: string, project: string): void {
  try {
    globalThis.localStorage?.setItem(
      REGISTRY_KEY,
      JSON.stringify({ ...readRegistry(), [docId]: project }),
    );
  } catch {
    // Storage unavailable: the document simply stays visible in the window that made it.
  }
}

/** The project of a document: from its `.design/` path, else from the shared registry, else null. */
export function projectOfDoc(docId: string, path: string | null | undefined): string | null {
  return projectOfPath(path) ?? readRegistry()[docId] ?? null;
}
