import { ChevronDown, ChevronRight, Folder, FolderOpen } from 'lucide-react';
import { type DragEvent, useState } from 'react';
import { flattenTree } from '../logic/tree';
import { useAssetsStore } from '../state/assetsStore';
import { ASSET_DRAG_TYPE, readDraggedPaths } from './assetIcons';
import { cn } from './cn';

export function FolderTree() {
  const tree = useAssetsStore((s) => s.tree);
  const folder = useAssetsStore((s) => s.folder);
  const expanded = useAssetsStore((s) => s.expanded);
  const openFolder = useAssetsStore((s) => s.openFolder);
  const toggleExpanded = useAssetsStore((s) => s.toggleExpanded);
  const moveTo = useAssetsStore((s) => s.moveTo);
  const [dropTarget, setDropTarget] = useState<string | null>(null);

  if (!tree) {
    return (
      <aside
        aria-label="Folders"
        className="flex w-40 shrink-0 flex-col border-r border-line bg-panel p-2 text-[11px] text-fg-muted"
      >
        No folders
      </aside>
    );
  }

  const rows = flattenTree(tree, new Set(expanded));

  const handleDragOver = (event: DragEvent<HTMLLIElement>, path: string) => {
    if (!event.dataTransfer.types.includes(ASSET_DRAG_TYPE)) return;
    event.preventDefault();
    event.dataTransfer.dropEffect = 'move';
    setDropTarget(path);
  };

  const handleDrop = (event: DragEvent<HTMLLIElement>, path: string) => {
    event.preventDefault();
    setDropTarget(null);
    const paths = readDraggedPaths(event.dataTransfer);
    if (paths.length === 0) return;
    void moveTo(paths, path);
  };

  return (
    <aside
      aria-label="Folders"
      className="flex w-40 shrink-0 flex-col overflow-y-auto border-r border-line bg-panel p-1.5"
    >
      <ul className="flex flex-col gap-0.5">
        {rows.map((row) => {
          const isCurrent = folder === row.node.path;
          const isDrop = dropTarget === row.node.path;
          const Icon = isCurrent || row.expanded ? FolderOpen : Folder;
          return (
            <li
              key={row.node.path || '__root__'}
              onDragOver={(e) => handleDragOver(e, row.node.path)}
              onDragLeave={() => {
                if (dropTarget === row.node.path) setDropTarget(null);
              }}
              onDrop={(e) => handleDrop(e, row.node.path)}
              style={{ paddingLeft: `${row.depth * 12}px` }}
              className={cn(
                'flex h-7 items-center gap-0.5 rounded-md pr-1.5 text-[11px] transition-colors',
                isCurrent ? 'bg-accent/20 text-fg' : 'text-fg-muted hover:bg-panel-3 hover:text-fg',
                isDrop && 'ring-1 ring-accent bg-accent/15',
              )}
            >
              {row.hasChildren ? (
                <button
                  type="button"
                  aria-label={
                    row.expanded ? `Collapse ${row.node.name}` : `Expand ${row.node.name}`
                  }
                  aria-expanded={row.expanded}
                  onClick={() => toggleExpanded(row.node.path)}
                  className="flex h-5 w-5 shrink-0 items-center justify-center rounded hover:bg-panel-2 focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-accent"
                >
                  {row.expanded ? (
                    <ChevronDown className="h-3 w-3" aria-hidden="true" />
                  ) : (
                    <ChevronRight className="h-3 w-3" aria-hidden="true" />
                  )}
                </button>
              ) : (
                <span className="h-5 w-5 shrink-0" aria-hidden="true" />
              )}
              <button
                type="button"
                aria-current={isCurrent ? 'true' : undefined}
                onClick={() => openFolder(row.node.path)}
                className="flex min-w-0 flex-1 items-center gap-1.5 rounded text-left focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-accent"
              >
                <Icon className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
                <span className="min-w-0 flex-1 truncate">{row.node.name || 'All'}</span>
                <span className="shrink-0 tabular-nums text-[10px] text-fg-muted">
                  {row.node.count}
                </span>
              </button>
            </li>
          );
        })}
      </ul>
    </aside>
  );
}
