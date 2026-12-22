import type { PluginStatus } from '@archa/bindings';
import { Button, ProgressBar } from '@archa/ui-kit';
import { useCallback, useEffect, useState } from 'react';
import { installPlugin, listPlugins, onPluginProgress, uninstallPlugin } from '../api/bgRemoveApi';

function formatMb(bytes: bigint | number): string {
  return `${(Number(bytes) / 1_000_000).toFixed(1)} MB`;
}

export function PluginsSettings() {
  const [plugins, setPlugins] = useState<PluginStatus[]>([]);
  const [baseUrl, setBaseUrl] = useState('');
  const [busyId, setBusyId] = useState<string | null>(null);
  const [pct, setPct] = useState<number>(0);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async (overrideUrl?: string) => {
    try {
      const url = (overrideUrl ?? baseUrl).trim() || undefined;
      setPlugins(await listPlugins(url));
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  }, [baseUrl]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  useEffect(() => {
    return onPluginProgress((p) => {
      const total = Number(p.overallTotal);
      const recv = Number(p.overallReceived);
      if (total > 0) setPct(Math.round((recv / total) * 100));
    });
  }, []);

  async function handleInstall(id: string) {
    setBusyId(id);
    setPct(0);
    setError(null);
    try {
      const url = baseUrl.trim() || undefined;
      await installPlugin(id, false, url);
      await refresh(baseUrl);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusyId(null);
    }
  }

  async function handleUninstall(id: string) {
    setBusyId(id);
    setError(null);
    try {
      await uninstallPlugin(id);
      await refresh(baseUrl);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusyId(null);
    }
  }

  return (
    <div className="mt-4 border-t pt-3 text-xs">
      <h3 className="mb-2 font-semibold">Plugin resmi</h3>
      <label className="mb-2 flex flex-col gap-1">
        <span>URL server plugin (opsional; default: GitHub Releases)</span>
        <input
          type="text"
          className="rounded border px-2 py-1"
          placeholder="https://github.com/zemetia/archa-dev/releases/download"
          value={baseUrl}
          onChange={(e) => setBaseUrl(e.target.value)}
        />
      </label>
      {error && <p className="mb-2 text-red-500">{error}</p>}
      <div className="flex flex-col gap-2">
        {plugins.map((p) => (
          <div key={p.id} className="rounded border p-2">
            <div className="flex items-center justify-between">
              <span className="font-medium">
                {p.name} v{p.version}
              </span>
              <span className="opacity-70">
                {p.state === 'installed'
                  ? 'Terpasang'
                  : p.state === 'update_available'
                    ? `Update tersedia (${p.installedVersion} → ${p.version})`
                    : 'Belum terpasang'}
              </span>
            </div>
            <p className="mt-1 opacity-80">{p.description}</p>
            <p className="mt-1 opacity-70">
              Lisensi: {p.license} · Wajib: {formatMb(p.totalRequiredBytes)} · Opsional:{' '}
              {formatMb(p.totalOptionalBytes)}
            </p>
            <div className="mt-2 flex items-center gap-2">
              {p.state !== 'installed' && (
                <Button disabled={busyId !== null} onClick={() => void handleInstall(p.id)}>
                  {busyId === p.id
                    ? `Mengunduh… ${pct}%`
                    : p.state === 'update_available'
                      ? 'Update'
                      : 'Install'}
                </Button>
              )}
              {p.state !== 'not_installed' && (
                <Button disabled={busyId !== null} onClick={() => void handleUninstall(p.id)}>
                  Uninstall
                </Button>
              )}
            </div>
            {busyId === p.id && (
              <div className="mt-2">
                <ProgressBar value={pct} label={`Mengunduh ${p.name}`} />
              </div>
            )}
          </div>
        ))}
      </div>
    </div>
  );
}
