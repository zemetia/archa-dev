import { useEffect } from 'react';
import { onFilesDropped } from '../api/assetsApi';
import { useAssetsStore } from '../state/assetsStore';

/** Files dropped on the window go into the library folder that is open. */
export function useDropImport(): void {
  const importPaths = useAssetsStore((s) => s.importPaths);
  useEffect(() => onFilesDropped((paths) => void importPaths(paths)), [importPaths]);
}
