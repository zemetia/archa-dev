import { describe, expect, it } from 'vitest';
import {
  formatBytes,
  formatDate,
  formatDimensions,
  formatDuration,
  kindLabel,
  originLabel,
} from './format';

describe('formatBytes', () => {
  it('formats bytes, kilobytes, megabytes and gigabytes', () => {
    expect(formatBytes(0)).toBe('0 B');
    expect(formatBytes(-10)).toBe('0 B');
    expect(formatBytes(12)).toBe('12 B');
    expect(formatBytes(340 * 1024)).toBe('340 KB');
    expect(formatBytes(1.2 * 1024 * 1024)).toBe('1.2 MB');
    expect(formatBytes(2.5 * 1024 * 1024 * 1024)).toBe('2.5 GB');
  });
});

describe('formatDuration', () => {
  it('formats seconds as m:ss or h:mm:ss', () => {
    expect(formatDuration(0)).toBe('0:00');
    expect(formatDuration(-5)).toBe('0:00');
    expect(formatDuration(65)).toBe('1:05');
    expect(formatDuration(3661)).toBe('1:01:01');
  });
});

describe('formatDimensions', () => {
  it('formats valid dimensions and returns empty otherwise', () => {
    expect(formatDimensions(1920, 1080)).toBe('1920 × 1080');
    expect(formatDimensions(null, 1080)).toBe('');
    expect(formatDimensions(1920, undefined)).toBe('');
    expect(formatDimensions(0, 1080)).toBe('');
  });
});

describe('labels', () => {
  it('maps asset kinds to display labels', () => {
    expect(kindLabel('image')).toBe('Image');
    expect(kindLabel('svg')).toBe('SVG');
    expect(kindLabel('video')).toBe('Video');
    expect(kindLabel('audio')).toBe('Audio');
    expect(kindLabel('model3d')).toBe('3D model');
    expect(kindLabel('texture')).toBe('Texture');
    expect(kindLabel('font')).toBe('Font');
    expect(kindLabel('scene')).toBe('Scene');
    expect(kindLabel('other')).toBe('Other');
  });

  it('maps asset origins to display labels', () => {
    expect(originLabel('imported')).toBe('Imported');
    expect(originLabel('downloaded')).toBe('Downloaded');
    expect(originLabel('ai-generated')).toBe('AI generated');
    expect(originLabel('exported')).toBe('Exported');
  });
});

describe('formatDate', () => {
  it('formats unix seconds as YYYY-MM-DD HH:mm in local time', () => {
    const sample = new Date(2025, 3, 7, 9, 5).getTime() / 1000;
    expect(formatDate(sample)).toBe('2025-04-07 09:05');
    expect(formatDate(Number.NaN)).toBe('');
  });
});
