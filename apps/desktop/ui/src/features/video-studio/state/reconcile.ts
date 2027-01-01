import type { VideoProject } from '@archa/bindings';
import { deepEqual, mergeProjects } from '../engine/merge';

export interface Reconciled {
  /** What the studio shows next. */
  project: VideoProject;
  /** It still differs from disk (the studio's own changes survive and must be saved). */
  dirty: boolean;
  /** Something to tell the person (their unsaved work was merged with an agent edit), or null. */
  notice: string | null;
}

/**
 * Folds what is on disk now (`theirs`, usually an agent edit) into the studio. Unsaved studio changes are
 * never dropped silently: they are merged with the agent's edit (see `mergeProjects`), and when both
 * changed the same value the agent's wins and the notice says how many of the studio's changes lost.
 *
 * `synced` is the project as the studio last read or wrote it (the merge base).
 */
export function reconcile(
  synced: VideoProject | null,
  local: VideoProject,
  dirty: boolean,
  theirs: VideoProject,
): Reconciled {
  if (!dirty || deepEqual(local, theirs)) return { project: theirs, dirty: false, notice: null };
  // Nothing new on disk (a refresh event, or our own write): keep working on the studio's copy.
  if (synced && deepEqual(synced, theirs)) return { project: local, dirty: true, notice: null };
  if (!synced) {
    // No base to merge from: the agent's edit wins, the studio's copy stays one Undo away.
    return {
      project: theirs,
      dirty: false,
      notice:
        'The agent edited this video while you had unsaved changes; its version was loaded. ' +
        'Undo goes back to your version.',
    };
  }
  const { project, clashes } = mergeProjects(synced, local, theirs);
  const lost =
    clashes === 1
      ? "One of your changes clashed with the agent's and was replaced"
      : `${clashes} of your changes clashed with the agent's and were replaced`;
  const notice =
    clashes > 0
      ? `The agent edited this video while you had unsaved changes. ${lost}; Undo goes back to your version.`
      : 'The agent edited this video while you had unsaved changes; both were kept.';
  return { project, dirty: !deepEqual(project, theirs), notice };
}
