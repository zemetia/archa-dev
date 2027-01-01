import { ChevronRight } from 'lucide-react';
import { breadcrumbs } from '../logic/breadcrumbs';
import { useAssetsStore } from '../state/assetsStore';

export function Breadcrumbs() {
  const folder = useAssetsStore((s) => s.folder);
  const openFolder = useAssetsStore((s) => s.openFolder);
  const crumbs = breadcrumbs(folder);

  return (
    <nav
      aria-label="Folder breadcrumb"
      className="flex min-h-8 items-center gap-1 overflow-x-auto border-b border-line bg-panel px-2.5 text-[11px]"
    >
      <ol className="flex items-center gap-1">
        {crumbs.map((crumb, index) => {
          const isLast = index === crumbs.length - 1;
          return (
            <li key={crumb.path || '__root__'} className="flex items-center gap-1">
              {index > 0 && (
                <ChevronRight className="h-3 w-3 shrink-0 text-fg-muted" aria-hidden="true" />
              )}
              {isLast ? (
                <span aria-current="page" className="truncate font-medium text-fg">
                  {crumb.label}
                </span>
              ) : (
                <button
                  type="button"
                  onClick={() => openFolder(crumb.path)}
                  className="truncate rounded px-1 py-0.5 text-fg-muted transition-colors hover:bg-panel-3 hover:text-fg focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-accent"
                >
                  {crumb.label}
                </button>
              )}
            </li>
          );
        })}
      </ol>
    </nav>
  );
}
