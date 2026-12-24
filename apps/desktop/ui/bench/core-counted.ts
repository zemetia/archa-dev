// Bench-only alias of `@archa/core`: identical exports, but `runLayout` calls made by the canvas are counted.
import { runLayout as realRunLayout, type ArchaDocument } from '../../../../packages/legacy/core/src/index';

export * from '../../../../packages/legacy/core/src/index';

export const layoutCounter = { calls: 0 };
export function runLayout(doc: ArchaDocument): void {
  layoutCounter.calls++;
  realRunLayout(doc);
}
