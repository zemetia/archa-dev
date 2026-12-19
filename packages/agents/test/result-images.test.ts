import { describe, expect, it } from 'vitest';
import { resultImages } from '../src/agent-adapters';

describe('resultImages (web screenshots kept on chat steps)', () => {
  it('takes base64 png/jpeg/webp image blocks, at most 4, and ignores the rest', () => {
    const img = (mime: string) => ({ type: 'image', source: { type: 'base64', media_type: mime, data: 'AAAA' } });
    const content = [{ type: 'text', text: 'Section 2' }, img('image/png'), img('image/jpeg'), img('image/gif'), img('image/webp'), img('image/png'), img('image/png')];
    expect(resultImages(content).map((i) => i.mime)).toEqual(['image/png', 'image/jpeg', 'image/webp', 'image/png']);
    expect(resultImages('plain text')).toEqual([]);
  });
});
