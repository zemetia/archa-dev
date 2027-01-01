import type { SceneContext, SceneModule } from '../sceneContext';

export type CompileResult = { ok: true; module: SceneModule } | { ok: false; message: string };

export type RunResult = { ok: true } | { ok: false; message: string };

function formatError(err: unknown): string {
  if (err instanceof Error) return err.message;
  return String(err);
}

/**
 * Compiles untrusted scene code into a `SceneModule` (`setup` optional, `renderAt` required).
 * Never throws; returns a structured error message on failure.
 */
export function compileScene(code: string): CompileResult {
  try {
    const factory = new Function(
      `${code}\nreturn { setup: typeof setup === 'function' ? setup : undefined, renderAt: typeof renderAt === 'function' ? renderAt : undefined };`,
    ) as () => { setup?: unknown; renderAt?: unknown };

    const exported = factory();
    if (!exported || typeof exported.renderAt !== 'function') {
      return { ok: false, message: 'scene must define function renderAt(t, ctx)' };
    }

    const setup =
      typeof exported.setup === 'function' ? (exported.setup as SceneModule['setup']) : undefined;
    const renderAt = exported.renderAt as SceneModule['renderAt'];
    return { ok: true, module: { setup, renderAt } };
  } catch (err) {
    return { ok: false, message: formatError(err) };
  }
}

export function runSetup(module: SceneModule, ctx: SceneContext): RunResult {
  if (!module.setup) return { ok: true };
  try {
    module.setup(ctx);
    return { ok: true };
  } catch (err) {
    return { ok: false, message: formatError(err) };
  }
}

export function runRenderAt(module: SceneModule, t: number, ctx: SceneContext): RunResult {
  try {
    module.renderAt(t, ctx);
    return { ok: true };
  } catch (err) {
    return { ok: false, message: formatError(err) };
  }
}
