import { describe, expect, it } from 'vitest';
import { validateName } from './names';

describe('validateName', () => {
  it('accepts valid names', () => {
    expect(validateName('brand-assets')).toBeNull();
    expect(validateName('Hero Image 2025.png')).toBeNull();
  });

  it('rejects empty or whitespace-only names', () => {
    expect(validateName('')).not.toBeNull();
    expect(validateName('   ')).not.toBeNull();
  });

  it('rejects names starting with a dot', () => {
    expect(validateName('.hidden')).not.toBeNull();
  });

  it('rejects names containing forbidden characters', () => {
    for (const ch of ['/', '\\', ':', '*', '?', '"', '<', '>', '|']) {
      expect(validateName(`bad${ch}name`)).not.toBeNull();
    }
  });

  it('rejects names longer than 80 characters', () => {
    expect(validateName('a'.repeat(80))).toBeNull();
    expect(validateName('a'.repeat(81))).not.toBeNull();
  });
});
