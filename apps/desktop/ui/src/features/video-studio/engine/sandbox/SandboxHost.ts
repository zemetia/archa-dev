import type { CameraPose, ParamMap } from '../types';
import {
  isSandboxMessage,
  type HostMessage,
  type LoadedAsset,
  type SandboxMessage,
  type SnapshotRequest,
} from './protocol';
import runtimeUrl from './runtime.entry.ts?worker&url';
import { buildSandboxDocument } from './sandboxDocument';

const READY_TIMEOUT_MS = 10_000;

export interface SandboxHostOptions {
  parent: HTMLElement;
  width: number;
  height: number;
  pixelRatio?: number;
  visible?: boolean;
}

export interface LoadShotOptions {
  shotId: string;
  code: string;
  params: ParamMap;
  assets: LoadedAsset[];
  duration: number;
  seed: number;
}

export interface RenderArgs {
  t: number;
  pose: CameraPose;
  params: ParamMap;
}

export interface SnapshotArgs extends RenderArgs {
  mime: SnapshotRequest['mime'];
  quality: SnapshotRequest['quality'];
}

interface Deferred<T> {
  resolve: (value: T) => void;
  reject: (reason: Error) => void;
}

/** Resolves a possibly-relative Vite worker asset URL against a document base URL. */
export function resolveRuntimeUrl(url: string, baseHref: string): string {
  return new URL(url, baseHref).href;
}

/**
 * Pure request-matching helper for `SandboxHost`.
 * Maps incoming `SandboxMessage` replies to pending promises by `id` or `shotId`.
 */
export class PendingRequests {
  private nextId = 1;
  private pendingLoad: { shotId: string; deferred: Deferred<void> } | null = null;
  private pendingProbes = new Map<number, Deferred<boolean>>();
  private pendingRenders = new Map<number, Deferred<ArrayBuffer | undefined>>();

  allocateId(): number {
    const id = this.nextId;
    this.nextId += 1;
    return id;
  }

  trackLoad(shotId: string): Promise<void> {
    if (this.pendingLoad) {
      this.pendingLoad.deferred.reject(new Error('superseded by a newer loadShot request'));
    }
    return new Promise<void>((resolve, reject) => {
      this.pendingLoad = { shotId, deferred: { resolve, reject } };
    });
  }

  trackProbe(id: number): Promise<boolean> {
    return new Promise<boolean>((resolve, reject) => {
      this.pendingProbes.set(id, { resolve, reject });
    });
  }

  trackRender(id: number): Promise<ArrayBuffer | undefined> {
    return new Promise<ArrayBuffer | undefined>((resolve, reject) => {
      this.pendingRenders.set(id, { resolve, reject });
    });
  }

  settle(msg: SandboxMessage): boolean {
    switch (msg.type) {
      case 'loaded': {
        if (this.pendingLoad && this.pendingLoad.shotId === msg.shotId) {
          const { deferred } = this.pendingLoad;
          this.pendingLoad = null;
          deferred.resolve();
          return true;
        }
        return false;
      }
      case 'probed': {
        const deferred = this.pendingProbes.get(msg.id);
        if (!deferred) return false;
        this.pendingProbes.delete(msg.id);
        deferred.resolve(msg.deterministic);
        return true;
      }
      case 'rendered': {
        const deferred = this.pendingRenders.get(msg.id);
        if (!deferred) return false;
        this.pendingRenders.delete(msg.id);
        deferred.resolve(msg.buffer);
        return true;
      }
      case 'error': {
        const error = new Error(msg.message);
        if (msg.id !== undefined) {
          const renderDeferred = this.pendingRenders.get(msg.id);
          if (renderDeferred) {
            this.pendingRenders.delete(msg.id);
            renderDeferred.reject(error);
            return true;
          }
          const probeDeferred = this.pendingProbes.get(msg.id);
          if (probeDeferred) {
            this.pendingProbes.delete(msg.id);
            probeDeferred.reject(error);
            return true;
          }
        }
        if ((msg.stage === 'load' || msg.stage === 'setup') && this.pendingLoad) {
          const { deferred } = this.pendingLoad;
          this.pendingLoad = null;
          deferred.reject(error);
          return true;
        }
        return false;
      }
      default:
        return false;
    }
  }

  rejectAll(reason: Error): void {
    if (this.pendingLoad) {
      this.pendingLoad.deferred.reject(reason);
      this.pendingLoad = null;
    }
    for (const deferred of this.pendingProbes.values()) {
      deferred.reject(reason);
    }
    this.pendingProbes.clear();
    for (const deferred of this.pendingRenders.values()) {
      deferred.reject(reason);
    }
    this.pendingRenders.clear();
  }
}

export class SandboxHost {
  private readonly iframe: HTMLIFrameElement;
  private readonly pending = new PendingRequests();
  private readonly errorListeners = new Set<(message: string) => void>();
  private readonly handleMessage: (event: MessageEvent<unknown>) => void;
  private disposed = false;
  private previewRenderInFlight = false;

  private constructor(
    iframe: HTMLIFrameElement,
    handleMessage: (event: MessageEvent<unknown>) => void,
  ) {
    this.iframe = iframe;
    this.handleMessage = handleMessage;
  }

  static create(options: SandboxHostOptions): Promise<SandboxHost> {
    const iframe = document.createElement('iframe');
    iframe.setAttribute('sandbox', 'allow-scripts');
    iframe.style.border = '0';
    iframe.style.width = `${Math.max(1, options.width)}px`;
    iframe.style.height = `${Math.max(1, options.height)}px`;

    if (options.visible === false) {
      iframe.style.position = 'fixed';
      iframe.style.left = '-99999px';
      iframe.style.top = '0';
    } else {
      iframe.style.display = 'block';
      iframe.style.width = '100%';
      iframe.style.height = '100%';
    }

    const absoluteRuntimeUrl = resolveRuntimeUrl(runtimeUrl, window.location.href);
    iframe.srcdoc = buildSandboxDocument(absoluteRuntimeUrl);

    return new Promise<SandboxHost>((resolve, reject) => {
      let host: SandboxHost | null = null;
      let readySettled = false;

      const timer = window.setTimeout(() => {
        if (readySettled) return;
        readySettled = true;
        window.removeEventListener('message', onMessage);
        iframe.remove();
        reject(new Error('sandbox runtime timed out waiting for ready'));
      }, READY_TIMEOUT_MS);

      const onMessage = (event: MessageEvent<unknown>): void => {
        if (!iframe.contentWindow || event.source !== iframe.contentWindow) return;
        if (!isSandboxMessage(event.data)) return;
        const msg = event.data;

        if (!readySettled) {
          if (msg.type === 'ready') {
            readySettled = true;
            window.clearTimeout(timer);
            resolve(host as SandboxHost);
            return;
          }
          if (msg.type === 'error' && msg.stage === 'init') {
            readySettled = true;
            window.clearTimeout(timer);
            window.removeEventListener('message', onMessage);
            iframe.remove();
            reject(new Error(msg.message));
            return;
          }
        }

        if (host) {
          host.onSandboxMessage(msg);
        }
      };

      host = new SandboxHost(iframe, onMessage);
      window.addEventListener('message', onMessage);

      iframe.addEventListener(
        'load',
        () => {
          host?.post({
            type: 'init',
            width: Math.max(1, options.width),
            height: Math.max(1, options.height),
            pixelRatio: options.pixelRatio ?? (window.devicePixelRatio || 1),
          });
        },
        { once: true },
      );

      options.parent.appendChild(iframe);
    });
  }

  private onSandboxMessage(msg: SandboxMessage): void {
    this.pending.settle(msg);
    if (msg.type === 'error') {
      for (const listener of this.errorListeners) {
        listener(msg.message);
      }
    }
  }

  private post(message: HostMessage): void {
    if (this.disposed) return;
    this.iframe.contentWindow?.postMessage(message, '*');
  }

  loadShot(opts: LoadShotOptions): Promise<void> {
    if (this.disposed) return Promise.reject(new Error('sandbox host is disposed'));
    const promise = this.pending.trackLoad(opts.shotId);
    this.post({
      type: 'load',
      shotId: opts.shotId,
      code: opts.code,
      params: opts.params,
      assets: opts.assets,
      duration: opts.duration,
      seed: opts.seed,
    });
    return promise;
  }

  probe(): Promise<boolean> {
    if (this.disposed) return Promise.reject(new Error('sandbox host is disposed'));
    const id = this.pending.allocateId();
    const promise = this.pending.trackProbe(id);
    this.post({ type: 'probe', id });
    return promise;
  }

  /**
   * Renders one preview frame. Skips the frame if the previous preview render
   * has not yet been acknowledged so 60 fps playback stays responsive.
   */
  render(args: RenderArgs): Promise<void> {
    if (this.disposed || this.previewRenderInFlight) return Promise.resolve();
    this.previewRenderInFlight = true;
    const id = this.pending.allocateId();
    const promise = this.pending
      .trackRender(id)
      .then(() => undefined)
      .finally(() => {
        this.previewRenderInFlight = false;
      });
    this.post({
      type: 'render',
      id,
      t: args.t,
      pose: args.pose,
      params: args.params,
    });
    return promise;
  }

  async snapshot(args: SnapshotArgs): Promise<ArrayBuffer> {
    if (this.disposed) throw new Error('sandbox host is disposed');
    const id = this.pending.allocateId();
    const promise = this.pending.trackRender(id);
    this.post({
      type: 'render',
      id,
      t: args.t,
      pose: args.pose,
      params: args.params,
      snapshot: { mime: args.mime, quality: args.quality },
    });
    const buffer = await promise;
    if (!buffer) {
      throw new Error('sandbox returned no snapshot buffer');
    }
    return buffer;
  }

  resize(width: number, height: number): void {
    if (this.disposed) return;
    this.post({ type: 'resize', width: Math.max(1, width), height: Math.max(1, height) });
  }

  onError(cb: (message: string) => void): () => void {
    this.errorListeners.add(cb);
    return () => {
      this.errorListeners.delete(cb);
    };
  }

  dispose(): void {
    if (this.disposed) return;
    this.post({ type: 'dispose' });
    this.disposed = true;
    window.removeEventListener('message', this.handleMessage);
    this.pending.rejectAll(new Error('sandbox host disposed'));
    this.errorListeners.clear();
    this.iframe.remove();
  }
}
