import { homeTag } from '@archa/protocol/node';
import { KEYCHAIN_NAME, secretDelete, secretRead, secretWrite } from '../keyring';

/*
 * Where Model API keys live (blueprint AI_PROVIDERS/02): the OS keychain, never providers.json, a
 * document or a log. The core host runs in a utility process (no Electron safeStorage there) and
 * headless in `archa mcp`; the keychain serves both, so a key saved in the app works headless too.
 */

export interface SecretVault {
  /** Shown in Settings, e.g. "Windows Credential Manager". */
  readonly name: string;
  get(name: string): Promise<string | null>;
  set(name: string, value: string): Promise<void>;
  delete(name: string): Promise<void>;
}

/**
 * Entries are `archadev:<name>` (Windows target) / service "archadev", account `<name>` elsewhere. A custom
 * ARCHA_HOME (dev runs) uses service `archadev-<hash>`, so it never reads or overwrites the installed app's keys.
 */
export class KeychainVault implements SecretVault {
  readonly name = KEYCHAIN_NAME;
  constructor(private service = `archadev${homeTag()}`) {}
  async get(name: string) {
    const b = await secretRead(this.service, name);
    return b ? b.toString('utf8') : null;
  }
  set(name: string, value: string) { return secretWrite(this.service, name, Buffer.from(value, 'utf8')); }
  delete(name: string) { return secretDelete(this.service, name); }
}

/** In memory only (tests, or a machine without a keychain). */
export class MemoryVault implements SecretVault {
  readonly name = 'memory (not saved)';
  private items = new Map<string, string>();
  async get(name: string) { return this.items.get(name) ?? null; }
  async set(name: string, value: string) { this.items.set(name, value); }
  async delete(name: string) { this.items.delete(name); }
}
