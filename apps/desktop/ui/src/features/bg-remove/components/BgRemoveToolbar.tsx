import type { PluginStatus, RemoveBackgroundResult } from '@archa/bindings';
import { Button, ProgressBar } from '@archa/ui-kit';
import { useCallback, useEffect, useState } from 'react';
import {
  installPlugin,
  listPlugins,
  onPluginProgress,
  removeBackground,
} from '../api/bgRemoveApi';

const BG_REMOVE_PLUGIN_ID = 'background-remover';

function formatMb(bytes: bigint | number): string {
  return `${(Number(bytes) / 1_000_000).toFixed(1)} MB`;
}

export interface BgRemoveToolbarProps {
  /** Original image data URL or base64 (kept untouched for non-destructive restore). */
  imageBase64?: string;
  /** Optional local file path of the selected image. */
  imagePath?: string;
  /** Current preview mode callback (canvas integration hook). */
  onPreviewChange?: (state: {
    showOriginal: boolean;
    rgbaBase64: string | null;
    maskBase64: string | null;
  }) => void;
  /** Called with the full non-destructive result (RGBA PNG + separate mask PNG). */
  onResult?: (result: RemoveBackgroundResult) => void;
}

/**
 * Contextual toolbar for a selected image (Canva-style).
 * If the official `background-remover` plugin is not installed, clicking "Hapus background"
 * opens a compact Install card with download size and progress, then continues automatically.
 */
export function BgRemoveToolbar({
  imageBase64,
  imagePath,
  onPreviewChange,
  onResult,
}: BgRemoveToolbarProps) {
  const [plugin, setPlugin] = useState<PluginStatus | null>(null);
  const [showInstallCard, setShowInstallCard] = useState(false);
  const [showPanel, setShowPanel] = useState(false);
  const [installing, setInstalling] = useState(false);
  const [installPct, setInstallPct] = useState<number>(0);
  const [installLabel, setInstallLabel] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const [threshold, setThreshold] = useState(0.5);
  const [feather, setFeather] = useState(0);
  const [modelId, setModelId] = useState('birefnet-lite');
  const [provider, setProvider] = useState<'cpu' | 'directml' | 'auto'>('cpu');
  const [showOriginal, setShowOriginal] = useState(false);
  const [lastResult, setLastResult] = useState<RemoveBackgroundResult | null>(null);

  const refreshPlugin = useCallback(async () => {
    try {
      const list = await listPlugins();
      setPlugin(list.find((p) => p.id === BG_REMOVE_PLUGIN_ID) ?? null);
    } catch {
      setPlugin(null);
    }
  }, []);

  useEffect(() => {
    void refreshPlugin();
  }, [refreshPlugin]);

  useEffect(() => {
    return onPluginProgress((p) => {
      if (p.pluginId !== BG_REMOVE_PLUGIN_ID) return;
      const total = Number(p.overallTotal);
      const recv = Number(p.overallReceived);
      const pct = total > 0 ? Math.round((recv / total) * 100) : 0;
      setInstallPct(pct);
      setInstallLabel(`Mengunduh ${p.filePath} (${pct}%)`);
    });
  }, []);

  const installed = plugin?.state === 'installed' || plugin?.state === 'update_available';

  async function runRemoval(t = threshold, f = feather) {
    if (!imageBase64 && !imagePath) return;
    setBusy(true);
    setError(null);
    try {
      const res = await removeBackground({
        imagePath: imagePath ?? null,
        imageBase64: imageBase64 ?? null,
        modelId,
        precision: null,
        provider,
        threshold: t,
        feather: f,
        refineEdges: true,
        decontaminate: true,
        outputPath: null,
        maskOutputPath: null,
      });
      setLastResult(res);
      setShowOriginal(false);
      setShowPanel(true);
      onResult?.(res);
      onPreviewChange?.({
        showOriginal: false,
        rgbaBase64: res.rgbaBase64 ?? null,
        maskBase64: res.maskBase64 ?? null,
      });
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  }

  async function handleToolbarClick() {
    setError(null);
    if (!installed) {
      setShowInstallCard(true);
      return;
    }
    await runRemoval();
  }

  async function handleInstallAndContinue() {
    setInstalling(true);
    setInstallPct(0);
    setInstallLabel('Memulai unduhan…');
    setError(null);
    try {
      const updated = await installPlugin(BG_REMOVE_PLUGIN_ID, false);
      setPlugin(updated);
      setShowInstallCard(false);
      await runRemoval();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setInstalling(false);
    }
  }

  function handleToggleCompare() {
    const next = !showOriginal;
    setShowOriginal(next);
    onPreviewChange?.({
      showOriginal: next,
      rgbaBase64: lastResult?.rgbaBase64 ?? null,
      maskBase64: lastResult?.maskBase64 ?? null,
    });
  }

  function handleRestore() {
    setLastResult(null);
    setShowOriginal(true);
    setShowPanel(false);
    onPreviewChange?.({
      showOriginal: true,
      rgbaBase64: null,
      maskBase64: null,
    });
  }

  return (
    <div className="flex flex-col gap-2 text-xs">
      <div className="flex items-center gap-2 rounded border px-2 py-1.5">
        <Button
          disabled={busy || installing || (!imageBase64 && !imagePath)}
          onClick={() => void handleToolbarClick()}
        >
          {busy ? 'Menghapus…' : 'Hapus background'}
        </Button>
        {lastResult && (
          <>
            <Button onClick={handleToggleCompare}>
              {showOriginal ? 'Lihat sesudah' : 'Lihat sebelum'}
            </Button>
            <Button onClick={handleRestore}>Restore</Button>
          </>
        )}
      </div>

      {showInstallCard && !installed && (
        <div className="flex flex-col gap-2 rounded border p-3">
          <div className="font-semibold">Install plugin Hapus Background</div>
          <p className="opacity-80">
            Diproses lokal di komputer ini (gambar tidak dikirim ke server). Unduhan wajib:{' '}
            {formatMb(plugin?.totalRequiredBytes ?? 237_500_000)}.
          </p>
          {installing && <ProgressBar value={installPct} label={installLabel} />}
          <div className="flex items-center gap-2">
            <Button disabled={installing} onClick={() => void handleInstallAndContinue()}>
              {installing ? `Mengunduh… ${installPct}%` : 'Install & lanjutkan'}
            </Button>
            <Button disabled={installing} onClick={() => setShowInstallCard(false)}>
              Batal
            </Button>
          </div>
        </div>
      )}

      {showPanel && lastResult && (
        <div className="flex flex-col gap-2 rounded border p-3">
          <div className="flex items-center justify-between">
            <span className="font-medium">Refinement (non-destruktif)</span>
            <span className="opacity-70">
              {lastResult.providerUsed} · {(Number(lastResult.totalMs) / 1000).toFixed(1)}s
            </span>
          </div>

          <label className="flex flex-col gap-1">
            <span>Model</span>
            <select
              className="rounded border px-2 py-1"
              value={modelId}
              disabled={busy}
              onChange={(e) => setModelId(e.target.value)}
            >
              <option value="birefnet-lite">BiRefNet Lite (MIT)</option>
              <option value="birefnet-full">BiRefNet Full (MIT)</option>
              <option value="modnet">MODNet Portrait (Apache-2.0)</option>
            </select>
          </label>

          <label className="flex flex-col gap-1">
            <span>Provider</span>
            <select
              className="rounded border px-2 py-1"
              value={provider}
              disabled={busy}
              onChange={(e) => setProvider(e.target.value as 'cpu' | 'directml' | 'auto')}
            >
              <option value="cpu">CPU (stabil)</option>
              <option value="directml">DirectML (GPU Windows, fallback CPU)</option>
              <option value="auto">Otomatis</option>
            </select>
          </label>

          <label className="flex flex-col gap-1">
            <span>Presisi (threshold): {threshold.toFixed(2)}</span>
            <input
              type="range"
              min={0.05}
              max={0.95}
              step={0.01}
              value={threshold}
              disabled={busy}
              onChange={(e) => setThreshold(Number(e.target.value))}
            />
          </label>

          <label className="flex flex-col gap-1">
            <span>Feather: {feather.toFixed(1)} px</span>
            <input
              type="range"
              min={0}
              max={24}
              step={0.5}
              value={feather}
              disabled={busy}
              onChange={(e) => setFeather(Number(e.target.value))}
            />
          </label>

          <Button disabled={busy} onClick={() => void runRemoval(threshold, feather)}>
            {busy ? 'Memperbarui…' : 'Terapkan perubahan'}
          </Button>
        </div>
      )}

      {error && <p className="text-red-500">{error}</p>}
    </div>
  );
}
