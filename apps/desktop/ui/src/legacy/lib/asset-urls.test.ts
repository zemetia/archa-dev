import { describe, expect, it } from 'vitest';
import { resolveImageSrc } from './asset-urls';

describe('resolveImageSrc (F8)', () => {
  it('returns https and http URLs directly in Tauri (no unregistered archa-asset://remote/)', () => {
    const https = 'https://example.com/photo.png';
    const http = 'http://example.com/banner.jpg';
    expect(resolveImageSrc(https, 'tauri')).toBe(https);
    expect(resolveImageSrc(http, 'tauri')).toBe(http);
    expect(resolveImageSrc(https, 'web')).toBe(https);
  });

  it('keeps archa-asset://remote/ proxy URL in Electron', () => {
    const url = 'https://example.com/photo.png';
    expect(resolveImageSrc(url, 'electron')).toBe(
      `archa-asset://remote/${encodeURIComponent(url)}`,
    );
  });

  it('allows safe data:image/* and blob: URLs', () => {
    const png = 'data:image/png;base64,iVBORw0KGgo=';
    const svg = 'data:image/svg+xml;utf8,<svg></svg>';
    const blob = 'blob:http://localhost:1420/1234-5678';
    expect(resolveImageSrc(png, 'tauri')).toBe(png);
    expect(resolveImageSrc(svg, 'tauri')).toBe(svg);
    expect(resolveImageSrc(blob, 'tauri')).toBe(blob);
  });

  it('rejects dangerous schemes and non-image data URLs', () => {
    for (const bad of [
      'javascript:alert(1)',
      'JAVASCRIPT:alert(1)',
      'vbscript:msgbox(1)',
      'file:///etc/passwd',
      'ftp://example.com/a.png',
      'data:text/html,<script>alert(1)</script>',
      'data:application/octet-stream;base64,AAAA',
      'archa-asset://remote/https://example.com/a.png',
      'https://[invalid',
    ]) {
      expect(resolveImageSrc(bad, 'tauri'), `expected rejection for ${bad}`).toBe('');
    }
  });

  it('allows plain relative paths', () => {
    expect(resolveImageSrc('/images/logo.png', 'tauri')).toBe('/images/logo.png');
    expect(resolveImageSrc('images/logo.png', 'tauri')).toBe('images/logo.png');
  });
});
