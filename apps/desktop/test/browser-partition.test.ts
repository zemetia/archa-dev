import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { BROWSER_PARTITION } from '../src/main/browser-partition';

/* Sign-ins persist across windows and restarts (blueprint BROWSER → Sessions). */
describe('browser partition', () => {
  it('is a persistent, shared partition', () => {
    expect(BROWSER_PARTITION).toBe('persist:archa-browser');
    expect(BROWSER_PARTITION.startsWith('persist:')).toBe(true);
  });
  it('is the only partition the per-window browsers use', () => {
    const src = readFileSync(join(__dirname, '../src/main/browser.ts'), 'utf8');
    const partitions = [...src.matchAll(/partition:\s*([^,}]+)|fromPartition\(([^)]*)\)/g)].map((m) => (m[1] ?? m[2])!.trim());
    expect(partitions.length).toBeGreaterThan(0);
    for (const p of partitions) expect(p).toBe('PARTITION');
  });
});
