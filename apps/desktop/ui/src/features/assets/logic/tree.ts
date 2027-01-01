import type { FolderNode } from '@archa/bindings';
import type { TreeRow } from '../types';

/** Flattens a folder tree into visible rows, expanding only nodes in `expanded`. */
export function flattenTree(root: FolderNode, expanded: ReadonlySet<string>): TreeRow[] {
  const rows: TreeRow[] = [];

  const visit = (node: FolderNode, depth: number): void => {
    const hasChildren = node.children.length > 0;
    const isExpanded = expanded.has(node.path);
    rows.push({
      node,
      depth,
      expanded: isExpanded,
      hasChildren,
    });
    if (hasChildren && isExpanded) {
      for (const child of node.children) {
        visit(child, depth + 1);
      }
    }
  };

  visit(root, 0);
  return rows;
}

/** All ancestor folder paths for `path`, including the `''` root. */
export function ancestorsOf(path: string): string[] {
  const segments = path.split('/').filter((segment) => segment.length > 0);
  const result: string[] = [''];
  let cumulative = '';
  for (let i = 0; i < segments.length - 1; i += 1) {
    const segment = segments[i];
    if (segment === undefined) continue;
    cumulative = cumulative ? `${cumulative}/${segment}` : segment;
    result.push(cumulative);
  }
  return result;
}
