import { useEffect, useRef } from 'react';
import { absPathOf } from '../api/assetsApi';
import type { AssetEntry } from '../types';

export interface AssetMenuProps {
  x: number;
  y: number;
  target: AssetEntry;
  selectedPaths: string[];
  canUse: boolean;
  onRename: (entry: AssetEntry) => void;
  onMoveTo: (paths: string[]) => void;
  onDelete: (paths: string[]) => void;
  onShowInFolder?: (absPath: string) => void;
  onCopy: (text: string) => void;
  onUse?: (entry: AssetEntry) => void;
  onClose: () => void;
}

export function AssetMenu({
  x,
  y,
  target,
  selectedPaths,
  canUse,
  onRename,
  onMoveTo,
  onDelete,
  onShowInFolder,
  onCopy,
  onUse,
  onClose,
}: AssetMenuProps) {
  const menuRef = useRef<HTMLUListElement | null>(null);
  const effectivePaths = selectedPaths.includes(target.path) ? selectedPaths : [target.path];

  useEffect(() => {
    const onPointerDown = (event: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(event.target as Node)) {
        onClose();
      }
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') onClose();
    };
    window.addEventListener('mousedown', onPointerDown);
    window.addEventListener('keydown', onKeyDown);
    return () => {
      window.removeEventListener('mousedown', onPointerDown);
      window.removeEventListener('keydown', onKeyDown);
    };
  }, [onClose]);

  const handleShowInFolder = async () => {
    onClose();
    const abs = await absPathOf(target.path);
    onShowInFolder?.(abs);
  };

  const handleCopyPath = async () => {
    onClose();
    const abs = await absPathOf(target.path);
    onCopy(abs);
  };

  const itemClass =
    'flex w-full items-center rounded-md px-2.5 py-1.5 text-left text-[11px] text-fg transition-colors hover:bg-panel-3 focus-visible:outline-none focus-visible:bg-panel-3';

  return (
    <ul
      ref={menuRef}
      aria-label="Asset actions"
      style={{ left: x, top: y }}
      className="fixed z-50 min-w-40 rounded-lg border border-line bg-panel p-1 shadow-xl"
    >
      <li>
        <button
          type="button"
          className={itemClass}
          onClick={() => {
            onClose();
            onRename(target);
          }}
        >
          Rename
        </button>
      </li>
      <li>
        <button
          type="button"
          className={itemClass}
          onClick={() => {
            onClose();
            onMoveTo(effectivePaths);
          }}
        >
          Move to…
        </button>
      </li>
      {canUse && onUse && (
        <li>
          <button
            type="button"
            className={itemClass}
            onClick={() => {
              onClose();
              onUse(target);
            }}
          >
            Use in scene
          </button>
        </li>
      )}
      <li>
        <button type="button" className={itemClass} onClick={() => void handleShowInFolder()}>
          Show in folder
        </button>
      </li>
      <li>
        <button type="button" className={itemClass} onClick={() => void handleCopyPath()}>
          Copy path
        </button>
      </li>
      <li className="my-1 border-t border-line" aria-hidden="true" />
      <li>
        <button
          type="button"
          className="flex w-full items-center rounded-md px-2.5 py-1.5 text-left text-[11px] text-red-400 transition-colors hover:bg-red-500/15 focus-visible:outline-none focus-visible:bg-red-500/15"
          onClick={() => {
            onClose();
            onDelete(effectivePaths);
          }}
        >
          Delete
        </button>
      </li>
    </ul>
  );
}
