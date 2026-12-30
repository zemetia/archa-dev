import { beforeEach, describe, expect, it } from 'vitest';
import { projectOfDoc, projectOfPath, tagDocProject } from './project-scope';

describe('project scope', () => {
  beforeEach(() => {
    const store = new Map<string, string>();
    Object.defineProperty(globalThis, 'localStorage', {
      configurable: true,
      value: {
        getItem: (k: string) => store.get(k) ?? null,
        setItem: (k: string, v: string) => void store.set(k, v),
      },
    });
  });

  it('derives the project from a .design file path', () => {
    expect(projectOfPath('D:\\work\\my site\\.design\\home.archa')).toBe('D:\\work\\my site');
    expect(projectOfPath('D:/work/site/.DESIGN/a.archa')).toBe('D:/work/site');
    expect(projectOfPath('D:\\work\\site\\home.archa')).toBeNull();
    expect(projectOfPath(null)).toBeNull();
  });

  it('keeps a document created in a project window out of the general window', () => {
    expect(projectOfDoc('doc-1', null)).toBeNull();
    tagDocProject('doc-1', 'D:\\a b');
    expect(projectOfDoc('doc-1', null)).toBe('D:\\a b');
    expect(projectOfDoc('doc-2', null)).toBeNull();
  });

  it('prefers the path over the registry', () => {
    tagDocProject('doc-1', 'D:\\other');
    expect(projectOfDoc('doc-1', 'D:\\p\\.design\\x.archa')).toBe('D:\\p');
  });
});
