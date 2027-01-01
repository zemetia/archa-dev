import type { Crumb } from '../types';

function splitSegments(path: string): string[] {
  return path.split('/').filter((segment) => segment.length > 0);
}

/** Breadcrumb trail from the library root (`''`) down to `path`. */
export function breadcrumbs(path: string): Crumb[] {
  const crumbs: Crumb[] = [{ label: 'Assets', path: '' }];
  const segments = splitSegments(path);
  let cumulative = '';
  for (const segment of segments) {
    cumulative = cumulative ? `${cumulative}/${segment}` : segment;
    crumbs.push({ label: segment, path: cumulative });
  }
  return crumbs;
}

/** Parent folder path, or `''` when already at the root or a top-level entry. */
export function parentPath(path: string): string {
  const segments = splitSegments(path);
  if (segments.length <= 1) return '';
  return segments.slice(0, -1).join('/');
}
