import { describe, expect, it } from 'vitest';
import { saveStatus } from './saveStatus';

describe('saveStatus', () => {
  it('says saved when nothing is pending', () => {
    expect(saveStatus({ dirty: false, saving: false, failed: false })).toEqual({
      kind: 'saved',
      label: 'Saved',
    });
  });
  it('says unsaved after an edit, saving during the write, failed on an error', () => {
    expect(saveStatus({ dirty: true, saving: false, failed: false }).kind).toBe('unsaved');
    expect(saveStatus({ dirty: true, saving: true, failed: false }).kind).toBe('saving');
    expect(saveStatus({ dirty: true, saving: true, failed: true }).kind).toBe('failed');
  });
});
