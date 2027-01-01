import { lazy, Suspense, useEffect, useState } from 'react';
import { readAsset } from '../api/assetsApi';
import { kindLabel } from '../logic/format';
import type { AssetEntry } from '../types';
import { fileName, kindIcon, mimeForKind } from './assetIcons';

const Model3dPreview = lazy(() => import('./Model3dPreview'));

export interface PreviewSwitchProps {
  entry: AssetEntry;
}

function BlobPreview({ entry }: { entry: AssetEntry }) {
  const [url, setUrl] = useState<string | null>(null);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    let active = true;
    let created: string | null = null;
    setUrl(null);
    setFailed(false);

    readAsset(entry.path)
      .then((buf) => {
        if (!active) return;
        const mime = mimeForKind(entry.path, entry.kind);
        created = URL.createObjectURL(new Blob([buf], { type: mime }));
        setUrl(created);
      })
      .catch(() => {
        if (active) setFailed(true);
      });

    return () => {
      active = false;
      if (created) URL.revokeObjectURL(created);
    };
  }, [entry.kind, entry.path]);

  if (failed) {
    return (
      <div className="flex h-36 items-center justify-center rounded-lg bg-panel-2 text-[11px] text-fg-muted">
        Preview unavailable
      </div>
    );
  }

  if (!url) {
    return (
      <div className="flex h-36 items-center justify-center rounded-lg bg-panel-2 text-[11px] text-fg-muted">
        Loading preview…
      </div>
    );
  }

  if (entry.kind === 'image' || entry.kind === 'svg') {
    return (
      <div className="flex h-44 items-center justify-center overflow-hidden rounded-lg bg-panel-2 p-2">
        <img
          src={url}
          alt={fileName(entry.path)}
          className="max-h-full max-w-full object-contain"
        />
      </div>
    );
  }

  if (entry.kind === 'video') {
    return (
      <video src={url} controls className="max-h-48 w-full rounded-lg bg-black">
        <track kind="captions" />
      </video>
    );
  }

  return (
    <audio src={url} controls className="w-full">
      <track kind="captions" />
    </audio>
  );
}

export function PreviewSwitch({ entry }: PreviewSwitchProps) {
  if (
    entry.kind === 'image' ||
    entry.kind === 'svg' ||
    entry.kind === 'video' ||
    entry.kind === 'audio'
  ) {
    return <BlobPreview entry={entry} />;
  }

  if (entry.kind === 'model3d') {
    return (
      <Suspense
        fallback={
          <div className="flex h-[200px] items-center justify-center rounded-lg bg-panel-2 text-[11px] text-fg-muted">
            Loading 3D preview…
          </div>
        }
      >
        <Model3dPreview path={entry.path} />
      </Suspense>
    );
  }

  const Icon = kindIcon(entry.kind);
  return (
    <div className="flex h-28 flex-col items-center justify-center gap-1.5 rounded-lg bg-panel-2 text-fg-muted">
      <Icon className="h-6 w-6" aria-hidden="true" />
      <span className="text-[11px]">{kindLabel(entry.kind)}</span>
    </div>
  );
}
