import type { GlossaryEntry } from '@archa/platform';
import type { ChatImage } from '@archa/protocol';
import { formatGlossaryExpansion, type GlossaryExpandMode } from '../glossary';

/* Pure logic for the inline-badge chat composer (image, component, and glossary badges, serialization, rules). */

export type BadgeKind = 'image' | 'component' | 'glossary';

export type ComposerToken =
  | { kind: 'text'; text: string }
  | { kind: 'image'; id: string; image: ChatImage }
  | { kind: 'component'; id: string; nodeIds: string[]; label: string }
  | {
      kind: 'glossary';
      id: string;
      entry: GlossaryEntry;
      label: string;
      expandMode: GlossaryExpandMode;
    };

export interface SerializedComposer {
  prompt: string;
  images: ChatImage[];
  focus: string[];
}

/**
 * Label for a component badge:
 * - 1 component: its name (`"Button"`)
 * - N components: first name + remaining count (`"Komponen A +3 more"`)
 */
export function formatComponentBadgeLabel(names: readonly string[]): string {
  const clean = names.map((n) => n.trim()).filter(Boolean);
  if (clean.length === 0) return '';
  if (clean.length === 1) return clean[0]!;
  return `${clean[0]} +${clean.length - 1} more`;
}

/** Image badge label (1-based index). */
export const formatImageBadgeLabel = (index: number): string => `[Image #${index}]`;

/**
 * Whether a new canvas component click should replace the last auto-inserted component badge.
 * Returns `false` once the user has typed any character or clicked/moved caret inside the composer.
 */
export function shouldReplaceAutoComponentBadge(
  lastAutoBadgeId: string | null,
  committedByUser: boolean,
): boolean {
  return lastAutoBadgeId !== null && !committedByUser;
}

/**
 * Serializes inline composer tokens into the ordered prompt string, ordered image list, and focus IDs.
 * Text and badge order is preserved verbatim so the model sees each image/component in context.
 */
export function serializeComposerTokens(tokens: readonly ComposerToken[]): SerializedComposer {
  const images: ChatImage[] = [];
  const focusSet = new Set<string>();
  const parts: string[] = [];

  for (const token of tokens) {
    if (token.kind === 'text') {
      parts.push(token.text);
    } else if (token.kind === 'image') {
      images.push(token.image);
      parts.push(formatImageBadgeLabel(images.length));
    } else if (token.kind === 'component') {
      for (const id of token.nodeIds) focusSet.add(id);
      parts.push(`[${token.label}]`);
    } else {
      parts.push(formatGlossaryExpansion(token.entry, token.expandMode));
    }
  }

  return {
    prompt: parts.join(''),
    images,
    focus: [...focusSet],
  };
}

/** True when a token list contains no meaningful text or badges. */
export function isTokensEmpty(tokens: readonly ComposerToken[]): boolean {
  for (const t of tokens) {
    if (t.kind === 'image' || t.kind === 'component' || t.kind === 'glossary') return false;
    if (t.text.trim().length > 0) return false;
  }
  return true;
}

/** Finds an active `/skill` query immediately before `caret` inside plain text. */
export function findSlashQuery(
  textBeforeCaret: string,
): { start: number; end: number; query: string } | null {
  const match = /(^|\s)\/([a-z0-9-]*)$/i.exec(textBeforeCaret);
  if (!match) return null;
  const query = match[2]!;
  return {
    start: textBeforeCaret.length - query.length - 1,
    end: textBeforeCaret.length,
    query,
  };
}

export interface ImagePreview {
  id: string;
  /** 1-based, matches the `[Image #n]` badge in the text. */
  n: number;
  thumb: string;
  /** The full picture for the larger view. */
  full: string;
}

/** The thumbnails shown above the input, one per image badge and in the badges' order. */
export function imagePreviews(tokens: readonly ComposerToken[]): ImagePreview[] {
  const out: ImagePreview[] = [];
  for (const t of tokens) {
    if (t.kind !== 'image') continue;
    out.push({
      id: t.id,
      n: out.length + 1,
      thumb: t.image.thumb,
      full: `data:${t.image.mime};base64,${t.image.data}`,
    });
  }
  return out;
}

/** Keeps the previous array when nothing changed, so React does not re-render for every keystroke. */
export function samePreviews(a: readonly ImagePreview[], b: readonly ImagePreview[]): boolean {
  return a.length === b.length && a.every((p, i) => p.id === b[i]!.id && p.n === b[i]!.n);
}
