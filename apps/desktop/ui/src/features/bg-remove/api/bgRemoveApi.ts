import type {
  PluginDownloadProgress,
  PluginStatus,
  RemoveBackgroundRequest,
  RemoveBackgroundResult,
} from '@archa/bindings';
import { getPlatform } from '@archa/platform';

export function listPlugins(baseUrl?: string): Promise<PluginStatus[]> {
  return getPlatform().plugins.list(baseUrl);
}

export function installPlugin(
  pluginId: string,
  includeOptional: boolean,
  baseUrl?: string,
): Promise<PluginStatus> {
  return getPlatform().plugins.install(pluginId, includeOptional, baseUrl);
}

export function uninstallPlugin(pluginId: string): Promise<boolean> {
  return getPlatform().plugins.uninstall(pluginId);
}

export function removeBackground(
  request: RemoveBackgroundRequest,
): Promise<RemoveBackgroundResult> {
  return getPlatform().plugins.removeBackground(request);
}

export function onPluginProgress(cb: (progress: PluginDownloadProgress) => void) {
  return getPlatform().plugins.onProgress(cb);
}
